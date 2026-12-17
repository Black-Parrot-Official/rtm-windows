// Embed the app icon into rtm.exe's Win32 resources so Explorer, the taskbar
// and pinned-shortcut thumbnails all pick it up. Without this, Windows shows
// the generic exe icon and `with_icon()` only reaches the window's own HICON.

fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/rtm-icon.ico");
        println!("cargo:rerun-if-changed=assets/rtm.rc");
        embed_resource::compile("assets/rtm.rc", embed_resource::NONE);
    }
}
