//! Genera i collegamenti a FFmpeg dalla versione installata, così seguono i suoi aggiornamenti.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=src/ffmpeg.h");
    let mut include = Vec::new();
    for lib in ["libavformat", "libavcodec", "libswresample", "libswscale", "libavutil"] {
        let found =
            pkg_config::probe_library(lib).expect("servono le librerie di sviluppo di FFmpeg");
        include.extend(found.include_paths);
    }
    let bindings = bindgen::Builder::default()
        .header("src/ffmpeg.h")
        .clang_args(include.iter().map(|p| format!("-I{}", p.display())))
        .allowlist_function("av_(malloc|free|freep|frame_.*|packet_.*|read_frame|seek_frame|strerror|find_best_stream|log_set_level|opt_set.*|dict_.*)")
        .allowlist_function("av(format|codec|io)_(alloc_context3?|open_input|open2|close_input|find_stream_info|parameters_to_context|find_decoder|free_context|flush_buffers|send_packet|receive_frame|context_free)")
        .allowlist_function("avformat_(alloc_output_context2|new_stream|write_header|free_context)|avcodec_parameters_copy|avio_(open|closep)|av_(interleaved_write_frame|write_trailer)")
        .allowlist_function("avio_alloc_context|swr_.*|sws_(getCachedContext|scale|freeContext)|av_channel_layout_default|av_channel_layout_uninit")
        .allowlist_var("AVSEEK_.*|KALULU_.*|AV_NOPTS_VALUE|AV_LOG_.*|AVFMT_.*|AV_TIME_BASE|AVIO_FLAG_WRITE|AV_DISPOSITION_ATTACHED_PIC")
        .default_enum_style(bindgen::EnumVariation::Consts)
        .derive_default(false)
        .layout_tests(false)
        .generate_comments(false)
        .generate()
        .expect("FFmpeg non leggibile");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    bindings.write_to_file(out.join("ffmpeg.rs")).unwrap();
}
