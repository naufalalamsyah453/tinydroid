# Data modules v1 (experimental)

Close TinyDroid before changing modules. Use the native executable in a writable directory. On Windows substitute the versioned exe name and use Start-Process with -Wait for each command.

    ./tinydroid --module check example.zip
    ./tinydroid --module install example.zip
    ./tinydroid --module list
    ./tinydroid --module disable example
    ./tinydroid --module enable example
    ./tinydroid --module uninstall example

Install enables a module for the next launch. Uninstall first to replace it. The modules directory next to the executable is shared by all data profiles using that binary. Rename it while closed to recover from a bad module. Use trusted data only. No script interpreter or module code execution is provided.

A ZIP needs module.prop containing id=example and at least one supported file or property. Use ASCII names beginning with a letter, up to 64 characters, with letters, digits, dots, underscores and hyphens. Optional README.md and LICENSE are ignored. Store or deflate only, up to 256 entries and 32 MiB compressed and expanded, 64 KiB per metadata file.

* system.prop accepts debug.* and log.* lines, e.g. debug.example=yes. Explicit CLI properties take precedence.
* system/fonts/ accepts .ttf and .otf files directly under it.
* system/media/ accepts .png, .txt and .ogg files directly under it.

The native guest filesystem maps exact paths read-only. Files are visible on direct access. Directory enumeration needs an existing parent. Components reading the image directly or using cached fonts may ignore overlays. Lexicographically later module IDs win conflicts. No changes to the original image. No support for WASM, root, Zygisk, Xposed, shell installers or kernel modules. The Python archive inspector is preliminary. Native check is authoritative.

For a minimal demo save this as demo.py and run python3 demo.py.

    import zipfile
    with zipfile.ZipFile("example.zip", "w") as z:
        z.writestr("module.prop", "id=example\n")
        z.writestr("system.prop", "debug.example=yes\n")
        z.writestr("system/media/sample.txt", "demo")

## Windows manager

Open the toolbar menu that contains the FPS choices and select **Data modules...**. Alternatively launch the executable with `--module-ui`. This is a standalone window. Close the Android window before uninstalling a module. Install ZIP checks the package before asking for confirmation. Select a row to enable, disable or uninstall it. Refresh reloads changes made by another manager or the CLI. Start TinyDroid again to use the new settings. Linux uses the CLI above.
