//! Data-only module format v1. No archive path is used as a host filename.
use std::{collections::{BTreeMap, BTreeSet}, fs, io::Read, path::{Path, PathBuf}};
use tinydroid_core::zip::{Entry, Zip};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX: usize = 32 << 20;

fn root() -> Result<PathBuf> {
    Ok(std::env::current_exe()?.parent().ok_or("missing executable directory")?.join("modules"))
}

fn id_ok(s: &str) -> bool {
    s.len() <= 64 && s.starts_with(|c: char| c.is_ascii_alphabetic()) &&
        s.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)) && !s.ends_with('.')
}

fn data_path(s: &str) -> bool {
    let leaf = s.strip_prefix("system/fonts/").filter(|n| n.ends_with(".ttf") || n.ends_with(".otf"))
        .or_else(|| s.strip_prefix("system/media/").filter(|n| [".txt",".png",".ogg"].iter().any(|ext| n.ends_with(*ext))));
    leaf.is_some_and(|n| id_ok(n))
}

fn properties(s: &str) -> Result<BTreeMap<String,String>> {
    let mut out = BTreeMap::new();
    for line in s.lines().map(str::trim).filter(|s| !s.is_empty() && !s.starts_with('#')) {
        let (k,v) = line.split_once('=').ok_or("invalid system.prop")?;
        if !(k.starts_with("debug.") || k.starts_with("log.")) || !id_ok(k)
            || v.len() > 91 || v.chars().any(char::is_control) || out.insert(k.into(), v.into()).is_some() {
            return Err(format!("unsupported or duplicate property {k}").into());
        }
    }
    Ok(out)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut acc = !0u32;
    for b in bytes {
        acc ^= *b as u32;
        for _ in 0..8 { acc = (acc >> 1) ^ (0xedb88320 & (0u32.wrapping_sub(acc & 1))); }
    }
    !acc
}

#[derive(Default)]
struct Package {
    id: String,
    props: String,
    files: BTreeMap<String, Vec<u8>>,
}

fn inspect(path: &Path) -> Result<Package> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(MAX as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX { return Err("archive over 32 MiB".into()); }
    // Zip holds static slices. Only called once in the short-lived command process.
    let z = Zip::parse(bytes.leak(), "module").ok_or("invalid ZIP")?;
    if z.count > 256 { return Err("too many entries".into()); }
    let mut pkg = Package::default();
    let mut seen = BTreeSet::new();
    let mut budget = MAX;
    for i in 0..z.count {
        let e = Entry::at(z.nth(i));
        let name = std::str::from_utf8(e.name)?;
        if !seen.insert(name.to_ascii_lowercase()) { return Err("duplicate ZIP entry".into()); }
        if matches!(name, "system/" | "system/fonts/" | "system/media/") && e.size == 0 { continue; }
        if !data_path(name) && !matches!(name, "module.prop" | "system.prop" | "LICENSE" | "README.md") {
            return Err(format!("unsupported entry {name:?} (data modules only)").into());
        }
        budget = budget.checked_sub(e.size as usize).ok_or("expanded size over 32 MiB")?;
        if e.flags & 1 != 0 || !matches!(e.method,0|8) || (!data_path(name) && e.size > 65536) {
            return Err("encrypted, unsupported compression or oversized metadata".into());
        }
        let body = z.read(name).ok_or("cannot decompress")?;
        if body.len() != e.size as usize || crc32(&body) != e.crc { return Err("invalid size or CRC".into()); }
        match name {
            "module.prop" => {
                let mut ids = std::str::from_utf8(&body)?.lines().filter_map(|s| s.trim().strip_prefix("id="));
                pkg.id = ids.next().ok_or("missing id")?.to_owned();
                if !id_ok(&pkg.id) || ids.next().is_some() { return Err("invalid module id".into()); }
            }
            "system.prop" => { pkg.props = std::str::from_utf8(&body)?.into(); properties(&pkg.props)?; }
            "LICENSE" | "README.md" => (),
            _ => { pkg.files.insert(name.into(), body.into_owned()); }
        }
    }
    if pkg.id.is_empty() || (pkg.files.is_empty() && properties(&pkg.props)?.is_empty()) {
        return Err("missing module.prop or no supported content".into());
    }
    Ok(pkg)
}

fn dirs(root: &Path) -> Result<BTreeMap<String,PathBuf>> {
    let mut out = BTreeMap::new();
    if !root.try_exists()? { return Ok(out); }
    for item in fs::read_dir(root)? {
        let item = item?;
        let name = item.file_name();
        let Some(id) = name.to_str().and_then(|s| s.strip_prefix("mod-")).filter(|s| id_ok(s)) else { continue };
        if item.file_type()?.is_dir() { out.insert(id.into(), item.path()); }
    }
    Ok(out)
}

fn regular(path: PathBuf) -> Result<PathBuf> {
    if !fs::symlink_metadata(&path)?.file_type().is_file() { return Err("expected regular file".into()); }
    Ok(path)
}

type Map = BTreeMap<String,String>;
fn read_module(path: &Path) -> Result<(Map,Map)> {
    let props = properties(&fs::read_to_string(regular(path.join("props"))?)?)?;
    let mut files = Map::new();
    for (i,name) in fs::read_to_string(regular(path.join("index"))?)?.lines().enumerate() {
        if !data_path(name) { return Err("invalid overlay path".into()); }
        let file = regular(path.join(i.to_string()))?;
        files.insert(format!("/{name}"), file.to_str().ok_or("invalid host path")?.into());
    }
    Ok((props,files))
}

fn collect(root: &Path) -> Result<(Map,Map)> {
    let (mut props, mut files) = (Map::new(), Map::new());
    for (id,path) in dirs(root)? {
        if path.join("disable").exists() { continue; }
        match read_module(&path) {
            Ok((p,f)) => { props.extend(p); files.extend(f); }
            Err(e) => eprintln!("Skipping module {id}: {e}"),
        }
    }
    Ok((props,files))
}

pub fn load(props: &mut Vec<(String,String)>) -> Map {
    match root().and_then(|dir| collect(&dir)) {
        Ok((p,f)) => {
            for (key,value) in p {
                if !props.iter().any(|(k,_)| k == &key) { props.push((key,value)); }
            }
            f
        }
        Err(e) => { eprintln!("Skipping modules: {e}"); Map::new() }
    }
}

pub fn command(args: &[String]) -> Result<()> {
    let dir = root()?;
    match args {
        [op] if op == "list" => {
            for (id,path) in dirs(&dir)? {
                let state = if path.join("disable").exists() { "disabled" } else { "enabled" };
                println!("{id} {state}");
            }
        }
        [op, file] if op == "check" || op == "install" => {
            let p = inspect(Path::new(file))?;
            println!("{}: {} files, {} properties", p.id, p.files.len(), properties(&p.props)?.len());
            if op == "check" { return Ok(()); }
            fs::create_dir_all(&dir)?;
            let dest = dir.join(format!("mod-{}",p.id));
            if dest.try_exists()? { return Err("module already installed".into()); }
            let stage = dir.join(format!(".install-{}",std::process::id()));
            fs::create_dir(&stage)?;
            let install = || -> Result<()> {
                fs::write(stage.join("props"), &p.props)?;
                let mut index = String::new();
                for (i,(name,data)) in p.files.iter().enumerate() {
                    fs::write(stage.join(i.to_string()),data)?;
                    index.push_str(name);
                    index.push('\n');
                }
                fs::write(stage.join("index"),index)?;
                read_module(&stage)?;
                fs::rename(&stage,&dest)?;
                Ok(())
            };
            if let Err(err) = install() { let _ = fs::remove_dir_all(stage); return Err(err); }
        }
        [op,id] if id_ok(id) => {
            let path = dirs(&dir)?.remove(id).ok_or("unknown module")?;
            let flag = path.join("disable");
            match op.as_str() {
                "disable" => { if !flag.try_exists()? { fs::File::create_new(flag)?; } }
                "enable" => { read_module(&path)?; if flag.try_exists()? { fs::remove_file(flag)?; } }
                "uninstall" => fs::remove_dir_all(path)?,
                _ => return Err("unknown module command".into()),
            }
        }
        _ => return Err("--module list | check ZIP | install ZIP | enable ID | disable ID | uninstall ID".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tinydroid_core::vfs::Fs;

    #[test]
    fn overlay_lifecycle() {
        let tmp = std::env::temp_dir().join(format!("td-test-{}",std::process::id()));
        fs::create_dir(&tmp).unwrap();
        let image = tmp.join("image");
        let media = image.join("system/media");
        fs::create_dir_all(&media).unwrap();
        fs::write(media.join("sample.txt"), "base").unwrap();
        let module = tmp.join("mod-example");
        fs::create_dir(&module).unwrap();
        fs::write(module.join("index"), "system/media/sample.txt\n").unwrap();
        fs::write(module.join("0"), "demo").unwrap();
        fs::write(module.join("props"), "debug.example=yes").unwrap();
        for enabled in [true,false,true] {
            let (props,files) = collect(&tmp).unwrap();
            assert_eq!(props.get("debug.example").map(String::as_str), enabled.then_some("yes"));
            let mut guest = crate::os::fs::HostFs::new(image.to_str().unwrap(),tmp.join("storage").to_str().unwrap());
            for (g,h) in files { guest.bind(&g,&h); }
            let path = "/system/media/sample.txt";
            let fd = guest.open(path,0,0).unwrap();
            let mut buf = [0;4];
            assert_eq!(guest.read(fd,0,&mut buf).unwrap(),4);
            assert_eq!(&buf, if enabled { b"demo" } else { b"base" });
            guest.close(fd);
            assert!(guest.open(path,1,0).is_err());
            let flag = module.join("disable");
            if enabled { fs::write(flag, "").unwrap(); } else { fs::remove_file(flag).unwrap(); }
        }
        assert_eq!(fs::read(media.join("sample.txt")).unwrap(),b"base");
        fs::remove_dir_all(tmp).unwrap();
    }
}

#[cfg(windows)]
pub fn inventory() -> Result<Vec<(String, bool, String)>> {
    let mut rows = Vec::new();
    for (id, path) in dirs(&root()?)? {
        let enabled = !path.join("disable").exists();
        let summary = match read_module(&path) {
            Ok((p, f)) => format!("{} files, {} properties", f.len(), p.len()),
            Err(_) => "Invalid data".into(),
        };
        rows.push((id, enabled, summary));
    }
    Ok(rows)
}
