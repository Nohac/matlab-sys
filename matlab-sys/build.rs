//! Currently all environment variables are assumed to be and contain valid utf-8. If this does not apply to your use-case please consider reporting this as an issue at https://github.com/Tastaturtaste/matlab-sys/issues.
//! In the meantime this build script can be circumvented by using a cargo .config file with the links key. https://doc.rust-lang.org/cargo/reference/config.html#targettriplelinks.

const LINUX_MATLAB_LINKNAMES: &[&str] = &["mex", "mx", "mat", "eng"];
const WIN_MATLAB_LINKNAMES: &[&str] = &["libmex", "libmx", "libmat", "libeng"];
const LINUX_OCTAVE_LINKNAMES: &[&str] = &["octmex", "octinterp", "octave"];
const WINDOWS_GNU_OCTAVE_LINKNAMES: &[&str] = &["octmex", "octinterp", "octave"];

fn main() {
    // Check if we run on docs.rs and return early. We don't need to link to build documentation.
    if std::env::var("DOCS_RS").is_ok() {
        return;
    }

    // Check which platform we run on.
    let platform = match std::env::var("CARGO_CFG_TARGET_OS")
        .as_deref()
        .expect("Environment variable 'CARGO_CFG_TARGET_OS' not found.")
    {
        "windows" => OS::Windows,
        "linux" => OS::Linux,
        "macos" => OS::MacOS,
        unsupported_target => panic!("Target {unsupported_target} are currently unsupported."),
    };

    // This value is defined as the empty string if it is not needed for disambiguation for historical reasons.
    // https://doc.rust-lang.org/reference/conditional-compilation.html#target_env
    let target_env =
        std::env::var("CARGO_CFG_TARGET_ENV").expect("'CARGO_CFG_TARGET_ENV' not found");

    if is_octave_mode() {
        configure_octave(platform, &target_env);
        return;
    }

    configure_matlab(platform, &target_env);
}

fn configure_matlab(platform: OS, target_env: &str) {
    let matlabpath = get_matlab_path();
    // For better error messages check if the path to the Matlab installation actually exists and is readable.
    assert!(
        std::path::Path::new(&matlabpath)
            .try_exists()
            .unwrap_or_else(|_| panic!("Cannot check existence of path {matlabpath}")),
        "The path to the matlab installation does not exist: {matlabpath}"
    );

    // Tell cargo to look for shared libraries in the specified directory.
    let link_search_path = format!(
        "{matlabpath}/{}",
        match (platform, target_env) {
            (OS::Windows, "msvc") => "extern/lib/win64/microsoft/",
            (OS::Windows, "gnu") => "extern/lib/win64/mingw64/",
            (OS::Linux, _) => "bin/glnxa64/",
            _ => unimplemented!("Combination of {platform:?} and {target_env:?} not supported. Please raise an issue at https://github.com/Tastaturtaste/matlab-sys/issues with a description of your environment."),
        }
    );

    assert!(
        std::path::Path::new(&link_search_path)
            .try_exists()
            .unwrap_or_else(|_| panic!("Cannot check existence of path {link_search_path}")),
        "The path to the matlab link libraries does not exist: {link_search_path}"
    );
    println!("cargo:rustc-link-search={link_search_path}");

    // Tell cargo which libraries to link. On linux the standard linker 'ld' prepends the prefix 'lib' automatically for all libraries
    // while on windows the linker 'link.exe' uses the full filename, this step is handled separately depending on target platform.
    match platform {
        OS::Windows => {
            for lib in WIN_MATLAB_LINKNAMES {
                println!("cargo:rustc-link-lib={lib}");
            }
        }
        OS::Linux => {
            for lib in LINUX_MATLAB_LINKNAMES {
                println!("cargo:rustc-link-lib={lib}");
            }
        }
        OS::MacOS => unimplemented!(),
    }
}

fn configure_octave(platform: OS, target_env: &str) {
    match (platform, target_env) {
        (OS::Linux, _) => {}
        (OS::Windows, "gnu") => {}
        (OS::Windows, _) => {
            unimplemented!("Octave mode on windows currently supports only GNU targets.")
        }
        _ => unimplemented!("Octave mode is currently supported only on linux and windows-gnu."),
    }

    let libdirs = get_octave_lib_dirs();
    assert!(
        !libdirs.is_empty(),
        "No Octave library directories discovered. Set OCTAVE_LIBDIR or OCTAVE_LIBDIRS."
    );

    println!(
        "cargo:warning=matlab-sys: linking against Octave libs in {}",
        libdirs.join(",")
    );

    for libdir in &libdirs {
        assert!(
            std::path::Path::new(libdir)
                .try_exists()
                .unwrap_or_else(|_| panic!("Cannot check existence of path {libdir}")),
            "The path to the octave link libraries does not exist: {libdir}"
        );
        println!("cargo:rustc-link-search={libdir}");
    }

    let octave_linknames = match (platform, target_env) {
        (OS::Linux, _) => LINUX_OCTAVE_LINKNAMES,
        (OS::Windows, "gnu") => WINDOWS_GNU_OCTAVE_LINKNAMES,
        _ => unreachable!("validated above"),
    };

    for lib in octave_linknames {
        println!("cargo:rustc-link-lib={lib}");
    }
}

fn is_octave_mode() -> bool {
    std::env::var_os("CARGO_FEATURE_OCTAVE").is_some()
}

fn get_octave_lib_dirs() -> Vec<String> {
    if let Ok(paths) = std::env::var("OCTAVE_LIBDIRS") {
        let dirs = split_dirs(&paths);
        if !dirs.is_empty() {
            return dirs;
        }
    }

    if let Ok(path) = std::env::var("OCTAVE_LIBDIR") {
        if !path.trim().is_empty() {
            return vec![path];
        }
    }

    if let Ok(path) = run_cmd_capture("mkoctfile", &["-p", "OCTLIBDIR"]) {
        let trimmed = path.trim().to_owned();
        if !trimmed.is_empty() {
            return vec![trimmed];
        }
    }

    if let Ok(home) = std::env::var("OCTAVE_HOME") {
        let dirs = octave_home_lib_dirs(&home);
        if !dirs.is_empty() {
            return dirs;
        }
    }

    panic!(
        "Octave installation to link against not found. Set OCTAVE_LIBDIR/OCTAVE_LIBDIRS, ensure mkoctfile is in PATH, or set OCTAVE_HOME."
    )
}

fn split_dirs(raw: &str) -> Vec<String> {
    let mut dirs = Vec::new();
    for item in raw.split(&[':', ';'][..]) {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let candidate = trimmed.to_owned();
        if !dirs.iter().any(|existing| existing == &candidate) {
            dirs.push(candidate);
        }
    }
    dirs
}

fn octave_home_lib_dirs(home: &str) -> Vec<String> {
    let mut dirs = Vec::new();
    for candidate in [
        format!("{home}/lib"),
        format!("{home}/lib/octave"),
        format!("{home}/mingw64/lib"),
    ] {
        if std::path::Path::new(&candidate).exists()
            && !dirs.iter().any(|existing| existing == &candidate)
        {
            dirs.push(candidate);
        }
    }
    dirs
}

fn run_cmd_capture(program: &str, args: &[&str]) -> Result<String, String> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("Failed to run {program}: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "Command {program} {:?} failed with status {}",
            args, output.status
        ));
    }

    String::from_utf8(output.stdout).map_err(|e| format!("Invalid UTF-8 in command output: {e}"))
}

// Get the path to the matlab installation to link against. Prioritize an explicitly set path, otherwise try to run Matlab and ask it for its directory.
fn get_matlab_path() -> String {
    if let Ok(path) = std::env::var("MATLABPATH") {
        path
    } else if let Ok(cmd_output) = std::process::Command::new("matlab")
        .arg("-batch")
        .arg("disp(matlabroot)")
        .output()
    {
        String::from_utf8(cmd_output.stdout)
            .expect("The path to the Matlab installation is not valid utf-8")
            .trim() // Strip the newline matlab appends when using the disp() function
            .to_owned()
    } else {
        panic!("Matlab installation to link against not found. Specify the path to the installation to link against in the environment variable 'MATLABPATH' or make sure Matlab is callable from the command line.")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OS {
    Windows,
    Linux,
    MacOS,
}
