//! Su Windows mette icona e versione dentro l'eseguibile.

fn main() {
    println!("cargo:rerun-if-changed=../../pacchetti/icona.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../pacchetti/icona.ico");
        resource.set("ProductName", "bw2-decomp");
        resource.set("FileDescription", "bw2-decomp (non ufficiale)");
        resource.set("LegalCopyright", "GPL-3.0-only");
        resource.compile().expect("risorse di Windows");
    }
}
