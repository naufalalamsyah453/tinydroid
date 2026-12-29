//! Standalone UI process. Never interpret an archive as a command line.
use super::{Dialog, H, WndClass, Msg, wide, far, GetModuleHandleW, LoadCursorW,
    RegisterClassExW, CreateWindowExW, ShowWindow, SetForegroundWindow, GetMessageW,
    TranslateMessage, DispatchMessageW, DefWindowProcW, MessageBoxW, SetWindowTextW};
use std::cell::RefCell;

#[link(name="user32")]
extern "system" {
    fn SendMessageW(w: H, msg: u32, a: usize, b: isize) -> isize;
    fn GetDlgItem(w: H, id: i32) -> H;
    fn EnableWindow(w: H, enabled: i32) -> i32;
    fn PostQuitMessage(code: i32);
    fn IsDialogMessageW(w: H, msg: *mut Msg) -> i32;
}
#[link(name="gdi32")]
extern "system" { fn GetStockObject(index: i32) -> H; }

thread_local! {
    static ROWS: RefCell<Vec<(String,bool,String)>> = RefCell::new(Vec::new());
}
const TITLE: &str = "TinyDroid - Data modules";
const LIST: i32 = 101;
const INSTALL: i32 = 102;
const TOGGLE: i32 = 103;
const REMOVE: i32 = 104;
const REFRESH: i32 = 105;
const STATUS: i32 = 106;

unsafe fn notice(w: H, message: &str, flags: u32) -> i32 {
    MessageBoxW(w, wide(message).as_ptr(), wide(TITLE).as_ptr(), flags)
}

unsafe fn selected(w: H) -> Option<(String,bool,String)> {
    let index = SendMessageW(GetDlgItem(w,LIST),0x188,0,0);
    ROWS.with(|rows| rows.borrow().get(index as usize).cloned())
}

unsafe fn controls(w: H) {
    let row = selected(w);
    for id in [TOGGLE,REMOVE] { EnableWindow(GetDlgItem(w,id),row.is_some() as i32); }
    let label = if row.as_ref().is_some_and(|r| r.1) { "Disable" } else { "Enable" };
    SetWindowTextW(GetDlgItem(w,TOGGLE),wide(label).as_ptr());
    let info = row.map(|r| r.2).unwrap_or_else(|| "No module selected".into());
    SetWindowTextW(GetDlgItem(w,STATUS),wide(&info).as_ptr());
}

unsafe fn refresh(w: H, keep: Option<&str>) {
    let list = GetDlgItem(w,LIST);
    SendMessageW(list,0x184,0,0);
    let rows = match crate::modules::inventory() {
        Ok(v) => v,
        Err(e) => { notice(w,&e.to_string(),0x10); Vec::new() }
    };
    let mut index = 0;
    for (i,(id,on,_)) in rows.iter().enumerate() {
        if Some(id.as_str()) == keep { index = i; }
        let label = format!("  [{}]  {id}", if *on { "On" } else { "Off" });
        SendMessageW(list,0x180,0,wide(&label).as_ptr() as isize);
    }
    ROWS.with(|r| *r.borrow_mut() = rows);
    SendMessageW(list,0x186,index,0);
    controls(w);
}

unsafe fn pick_zip(w: H) -> Option<String> {
    let addr = far("comdlg32.dll",c"GetOpenFileNameW");
    if addr == 0 { notice(w,"File picker unavailable",0x10); return None; }
    let choose: unsafe extern "system" fn(*mut Dialog) -> i32 = std::mem::transmute(addr);
    let mut file = vec![0u16;32768];
    let filter = wide("Data module (*.zip)\0*.zip\0");
    let title = wide("Choose a trusted data module");
    let mut d: Dialog = std::mem::zeroed();
    d.size = std::mem::size_of::<Dialog>() as u32;
    d.owner = w;
    d.filter = filter.as_ptr();
    d.head = title.as_ptr();
    d.file = file.as_mut_ptr();
    d.nfile = file.len() as u32;
    d.flags = 0x80000 | 0x1000 | 0x800 | 0x4 | 0x8;
    if choose(&mut d) == 0 { return None; }
    String::from_utf16(&file[..file.iter().position(|x| *x == 0)?]).ok()
}

fn invoke(op: &str, value: &str) -> Result<String,String> {
    let out = std::env::current_exe().and_then(|exe| std::process::Command::new(exe)
        .args(["--module",op,value]).output()).map_err(|e| e.to_string())?;
    if !out.status.success() {
        let error = String::from_utf8_lossy(&out.stderr);
        return Err(if error.trim().is_empty() { format!("{op} failed") } else { error.trim().to_string() });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

unsafe fn action(w: H, id: i32) -> Result<(),String> {
    let mut keep = selected(w).map(|r| r.0);
    match id {
        INSTALL => {
            let Some(file) = pick_zip(w) else { return Ok(()) };
            let summary = invoke("check",&file)?;
            if notice(w,&format!("Install this module?\n\n{summary}\n\n{file}\n\nOnly install data from a trusted source."),0x124) != 6 { return Ok(()); }
            let installed = invoke("install",&file)?;
            keep = installed.split_once(':').map(|p| p.0.to_string());
        }
        TOGGLE | REMOVE => {
            let Some((name,on,_)) = selected(w) else { return Ok(()) };
            let op = if id == REMOVE {
                if notice(w,&format!("Uninstall {name}?\n\nClose TinyDroid first. This deletes the installed copy."),0x134) != 6 { return Ok(()); }
                "uninstall"
            } else if on { "disable" } else { "enable" };
            invoke(op,&name)?;
        }
        REFRESH => (),
        _ => return Ok(()),
    }
    refresh(w,keep.as_deref());
    Ok(())
}

unsafe extern "system" fn proc(w: H, msg: u32, a: usize, b: isize) -> isize {
    match msg {
        2 => { PostQuitMessage(0); 0 }
        0x111 => {
            let id = (a & 65535) as i32;
            if id == LIST && a >> 16 == 1 { controls(w); }
            else if a >> 16 == 0 {
                if let Err(e) = action(w,id) { notice(w,&e,0x10); }
            }
            0
        }
        _ => DefWindowProcW(w,msg,a,b),
    }
}

pub fn run() -> i32 {
    unsafe {
        let com = far("ole32.dll",c"CoInitializeEx");
        if com != 0 { let init: unsafe extern "system" fn(usize,u32)->i32 = std::mem::transmute(com); init(0,6); }
        let inst = GetModuleHandleW(std::ptr::null());
        let name = wide("TinyDroidModuleManager");
        let class = WndClass { size: std::mem::size_of::<WndClass>() as u32, style: 0, f: proc,
            cx: 0, wx: 0, inst, icon: 0, cursor: LoadCursorW(0,32512), back: 16, menu: 0, name: name.as_ptr(), small: 0 };
        if RegisterClassExW(&class) == 0 { return 2; }
        let w = CreateWindowExW(0,name.as_ptr(),wide(TITLE).as_ptr(),0x00ca0000,
            i32::MIN,0,580,410,0,0,inst,0);
        if w == 0 { return 2; }
        let font = GetStockObject(17);
        for (class,label,id,x,y,width,height,style) in [
            ("STATIC","Installed data modules",100,18,19,320,22,0),
            ("BUTTON","Install ZIP...",INSTALL,416,10,126,30,0x10000),
            ("LISTBOX","",LIST,18,51,524,196,0x00b10101),
            ("STATIC","",STATUS,18,251,520,21,0),
            ("BUTTON","Enable",TOGGLE,18,278,110,30,0x10000),
            ("BUTTON","Uninstall...",REMOVE,138,278,110,30,0x10000),
            ("BUTTON","Refresh",REFRESH,432,278,110,30,0x10000),
            ("STATIC","Restart TinyDroid to apply changes. Only data files and debug/log properties are supported.",107,18,322,524,34,0),
        ] {
            let h = CreateWindowExW(0,wide(class).as_ptr(),wide(label).as_ptr(),0x50000000 | style,
                x,y,width,height,w,id as H,inst,0);
            if h == 0 { return 2; }
            SendMessageW(h,0x30,font as usize,1);
        }
        refresh(w,None);
        ShowWindow(w,5);
        SetForegroundWindow(w);
        let mut msg = Msg::default();
        while GetMessageW(&mut msg,0,0,0) > 0 {
            if IsDialogMessageW(w,&mut msg) == 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
        }
        0
    }
}
