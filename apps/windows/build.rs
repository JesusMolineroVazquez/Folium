//! Mete el icono y el manifiesto en el ejecutable, si hay con qué.
fn main() {
    println!("cargo:rerun-if-changed=recursos");
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let sal = std::path::PathBuf::from(var("OUT_DIR"));
    let hecho = if var("CARGO_CFG_TARGET_ENV") == "gnu" {
        let o = sal.join("recursos.o");
        let v = ["x86_64-w64-mingw32-windres", "windres"];
        v.iter().any(|w| std::process::Command::new(w).args(["-I", "recursos", "recursos/folium.rc", "-o"]).arg(&o).status().is_ok_and(|s| s.success())).then_some(o)
    } else {
        let o = sal.join("recursos.res");
        std::process::Command::new("rc.exe").arg("/fo").arg(&o).arg("recursos/folium.rc").status().is_ok_and(|s| s.success()).then_some(o)
    };
    match hecho {
        Some(o) => println!("cargo:rustc-link-arg-bins={}", o.display()),
        None => println!("cargo:warning=no hay windres ni rc.exe: el ejecutable saldrá sin icono"),
    }
}
