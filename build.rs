//! Compiles the CUDA kernels with nvcc and links them in. Needs the CUDA toolkit and Visual C++ on the build machine only.
use std::{env, path::PathBuf, process::Command};

fn main() {
    winresource::WindowsResource::new().set_icon("assets/icon.ico").set("ProductName", "Ballistics Lab").set("FileDescription", "Ballistics Lab").compile().expect("icon");
    println!("cargo:rerun-if-changed=cuda/solver.cu");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=CUDA_PATH");
    println!("cargo:rerun-if-env-changed=BL_FLAGS");
    println!("cargo:rerun-if-env-changed=BL_QUICK"); // this card generation only, for quick builds
    let cuda = env::var("CUDA_PATH").map(PathBuf::from).unwrap_or_else(|_| {
        let all = std::fs::read_dir("C:/Program Files/NVIDIA GPU Computing Toolkit/CUDA").expect("install the NVIDIA CUDA toolkit");
        all.flatten().map(|d| d.path()).filter(|p| p.join("bin/nvcc.exe").exists()).max().expect("no nvcc found in the CUDA toolkit folder")
    });
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let lib = out.join("solver.lib");
    let mut c = Command::new(cuda.join("bin/nvcc.exe"));
    // find cl.exe the way Visual Studio's own tools do
    let vswhere = PathBuf::from(env::var("ProgramFiles(x86)").unwrap()).join("Microsoft Visual Studio/Installer/vswhere.exe");
    let r = Command::new(vswhere)
        .args(["-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-find", "VC/Tools/MSVC/**/bin/Hostx64/x64/cl.exe"])
        .output().expect("vswhere failed");
    let found = String::from_utf8_lossy(&r.stdout);
    let cl = found.lines().max().expect("no Visual C++ compiler found").to_string();
    c.arg("-ccbin").arg(PathBuf::from(&cl).parent().unwrap());
    let st = c.args(["-lib", "-O3", "--use_fast_math", "-std=c++17", "-Xcompiler", "/MT", "-Xcompiler", "/O2", "-Xcudafe", "--display_error_number"])
        .args(if env::var("BL_QUICK").is_ok() { &["-gencode", "arch=compute_86,code=sm_86"][..] } else { &["-gencode", "arch=compute_75,code=sm_75", "-gencode", "arch=compute_86,code=sm_86", "-gencode", "arch=compute_89,code=[sm_89,compute_89]"][..] })
        .args(env::var("BL_FLAGS").unwrap_or_default().split_whitespace()) // trials: more options for nvcc
        .arg("-o").arg(&lib).arg("cuda/solver.cu").status().expect("nvcc did not start");
    assert!(st.success(), "nvcc failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-search=native={}", cuda.join("lib/x64").display());
    println!("cargo:rustc-link-lib=static=solver");
    println!("cargo:rustc-link-lib=static=cudart_static");
}
