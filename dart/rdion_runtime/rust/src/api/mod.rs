pub mod cancel;
pub mod client;
/// flutter_rust_bridge:ignore
mod client_impls;
/// flutter_rust_bridge:ignore
mod ext_wrap;
pub mod extension;
pub mod proxy;
pub mod value;
use flutter_rust_bridge::frb;
// pub mod data_comp;

/// A runtime log record forwarded to Dart by [runtime_log_stream].
pub struct RuntimeLogRecord {
    /// `error`, `warn`, `info`, `debug` or `trace`.
    pub level: String,
    /// The module path that emitted the record.
    pub target: String,
    pub message: String,
}

type DartLogSink = std::sync::Arc<crate::frb_generated::StreamSink<RuntimeLogRecord>>;

static DART_LOG_SINK: std::sync::Mutex<Option<DartLogSink>> = std::sync::Mutex::new(None);

thread_local! {
    // flutter_rust_bridge logs through the `log` crate itself, so adding to
    // the sink can emit a record that would land back here.
    static FORWARDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn forward_record(record: &dion_runtime::logger::LogRecord) {
    let sink = DART_LOG_SINK
        .lock()
        .ok()
        .and_then(|sink| sink.as_ref().cloned());
    let Some(sink) = sink else {
        eprintln!(
            "[dion {} {}] {}",
            record.level, record.target, record.message
        );
        return;
    };
    if FORWARDING.with(|f| f.replace(true)) {
        return;
    }
    let sent = sink.add(RuntimeLogRecord {
        level: record.level.as_str().to_ascii_lowercase(),
        target: record.target.clone(),
        message: record.message.clone(),
    });
    FORWARDING.with(|f| f.set(false));
    if sent.is_err() {
        eprintln!(
            "[dion {} {}] {}",
            record.level, record.target, record.message
        );
    }
}

#[frb(init)]
pub fn lets_init_app_here() {
    flutter_rust_bridge::setup_default_user_utils();
    // Records go to stderr (the `flutter run` console and logcat) until Dart
    // subscribes through [runtime_log_stream].
    let _ = dion_runtime::logger::init_logger(forward_record);
    dion_runtime::logger::set_log_level(if cfg!(debug_assertions) {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    });
}

/// Forwards every runtime log record (extension load failures, proxy errors,
/// ...) to Dart instead of stderr. A later call replaces the earlier stream.
pub fn runtime_log_stream(sink: crate::frb_generated::StreamSink<RuntimeLogRecord>) {
    if let Ok(mut slot) = DART_LOG_SINK.lock() {
        *slot = Some(std::sync::Arc::new(sink));
    }
}

#[frb(sync)]
pub fn set_runtime_log_level(level: String) -> bool {
    match level.parse::<log::LevelFilter>() {
        Ok(level) => {
            dion_runtime::logger::set_log_level(level);
            true
        }
        Err(_) => false,
    }
}
