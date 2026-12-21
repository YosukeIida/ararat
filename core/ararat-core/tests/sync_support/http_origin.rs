use std::sync::LazyLock;

pub fn loopback() -> &'static str {
    static ORIGIN: LazyLock<String> = LazyLock::new(|| {
        let port = std::env::var_os("ARARAT_SYNC_HTTP_PORT")
            .map(|value| value.into_string().unwrap().parse::<u16>().unwrap())
            .unwrap_or(18759);
        format!("http://127.0.0.1:{port}")
    });
    &ORIGIN
}
