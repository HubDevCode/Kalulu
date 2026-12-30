//! Genera i collegamenti a FFmpeg: su Linux dalla versione installata, così seguono i suoi aggiornamenti; su
//! Android, iPhone e Windows da quella costruita apposta, messa dentro all'app.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=src/ffmpeg.h");
    let system = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let (android, windows) = (system == "android", system == "windows");
    let mut include = Vec::new();
    if android {
        // Quella ridotta di `android/ffmpeg.sh`, messa dentro all'app.
        let abi = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
            Ok("aarch64") => "arm64-v8a",
            _ => "x86_64",
        };
        let folder = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../target/android/ffmpeg").join(abi);
        assert!(folder.join("lib/libavcodec.a").exists(), "prima serve: android/ffmpeg.sh {abi}");
        println!("cargo:rustc-link-search=native={}", folder.join("lib").display());
        for lib in ["avformat", "avcodec", "swresample", "swscale", "avutil"] {
            println!("cargo:rustc-link-lib=static={lib}");
        }
        println!("cargo:rustc-link-lib=z");
        println!("cargo:rustc-link-lib=aaudio");
        // L'encoder del telefono.
        println!("cargo:rustc-link-lib=mediandk");
        println!("cargo:rustc-link-lib=android");
        println!("cargo:rerun-if-changed={}", folder.join("lib/libavcodec.a").display());
        include.push(folder.join("include"));
    }
    let (mut arguments, ios) = (Vec::new(), system == "ios");
    if ios {
        // Quella ridotta di `ios/ffmpeg.sh`: una per l'iPhone e una per il simulatore.
        let target = std::env::var("TARGET").unwrap_or_default();
        let (kind, sdk) = if target.ends_with("-sim") { ("simulatore", "iphonesimulator") } else { ("iphone", "iphoneos") };
        let folder = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../target/ios/ffmpeg").join(kind);
        assert!(folder.join("lib/libavcodec.a").exists(), "prima serve: ios/ffmpeg.sh {kind}");
        println!("cargo:rustc-link-search=native={}", folder.join("lib").display());
        for lib in ["avformat", "avcodec", "swresample", "swscale", "avutil"] {
            println!("cargo:rustc-link-lib=static={lib}");
        }
        for framework in ["AudioToolbox", "CoreFoundation", "CoreMedia", "CoreVideo", "VideoToolbox"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
        println!("cargo:rustc-link-lib=z");
        println!("cargo:rerun-if-changed={}", folder.join("ricetta").display());
        include.push(folder.join("include"));
        let found = std::process::Command::new("xcrun").args(["--sdk", sdk, "--show-sdk-path"]).output();
        if let Ok(path) = found.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()) {
            arguments.push(format!("-isysroot{path}"));
        }
    }
    if windows {
        let folder = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../target/windows/ffmpeg");
        assert!(folder.join("lib/libavcodec.a").exists(), "prima serve: windows/ffmpeg.sh");
        println!("cargo:rustc-link-search=native={}", folder.join("lib").display());
        for lib in ["avformat", "avcodec", "swresample", "swscale", "avutil", "x264", "dav1d"] {
            println!("cargo:rustc-link-lib=static={lib}");
        }
        // Rete cifrata, numeri a caso e misure del processore: sono di Windows.
        for lib in ["ws2_32", "secur32", "ncrypt", "crypt32", "bcrypt", "ole32", "user32"] {
            println!("cargo:rustc-link-lib={lib}");
        }
        println!("cargo:rerun-if-changed={}", folder.join("ricetta").display());
        include.push(folder.join("include"));
    }
    for lib in ["libavformat", "libavcodec", "libswresample", "libswscale", "libavutil"] {
        if android || windows || ios {
            break;
        }
        let found =
            pkg_config::probe_library(lib).expect("servono le librerie di sviluppo di FFmpeg");
        include.extend(found.include_paths);
    }
    let bindings = bindgen::Builder::default()
        .header("src/ffmpeg.h")
        .clang_args(arguments)
        .clang_args(include.iter().map(|p| format!("-I{}", p.display())))
        .allowlist_function("av_(malloc|free|freep|frame_.*|packet_.*|read_frame|seek_frame|strerror|find_best_stream|log_set_level|opt_set.*|dict_.*)")
        .allowlist_function("av(format|codec|io)_(alloc_context3?|open_input|open2|close_input|find_stream_info|parameters_to_context|find_decoder|free_context|flush_buffers|send_packet|receive_frame|context_free)")
        .allowlist_function("avformat_(alloc_output_context2|new_stream|write_header|free_context)|avcodec_parameters_copy|avio_(open|closep)|av_(interleaved_write_frame|write_trailer)")
        .allowlist_function("avcodec_(find_encoder_by_name|send_frame|receive_packet|parameters_from_context)")
        .allowlist_function("avio_alloc_context|swr_.*|sws_(getCachedContext|scale|freeContext|getCoefficients|setColorspaceDetails)|av_channel_layout_default|av_channel_layout_uninit")
        .allowlist_var("AVSEEK_.*|KALULU_.*|AV_NOPTS_VALUE|AV_LOG_.*|AVFMT_.*|AV_TIME_BASE|AVIO_FLAG_WRITE|AV_DISPOSITION_ATTACHED_PIC|AV_CODEC_FLAG_GLOBAL_HEADER|SWS_CS_ITU709")
        .default_enum_style(bindgen::EnumVariation::Consts)
        .derive_default(false)
        .layout_tests(false)
        .generate_comments(false)
        .generate()
        .expect("FFmpeg non leggibile");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    bindings.write_to_file(out.join("ffmpeg.rs")).unwrap();
}
