//! Only runs when the user has switched weather on, and never in `--try`.
use serde_json::Value;
use std::ffi::c_void;
use windows::core::{w, HSTRING};
use windows::Win32::Networking::WinHttp::*;
use winz_shared::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Cloudy,
    Rain,
    Storm,
    Snow,
}

impl Sky {
    pub fn name(self) -> &'static str {
        match self {
            Sky::Clear => t("Trời quang"),
            Sky::Cloudy => t("Nhiều mây"),
            Sky::Rain => t("Có mưa"),
            Sky::Storm => t("Có dông"),
            Sky::Snow => t("Có tuyết"),
        }
    }

    fn from_code(code: u64) -> Self {
        match code {
            0 | 1 => Sky::Clear,
            51..=67 | 80..=82 => Sky::Rain,
            71..=77 | 85 | 86 => Sky::Snow,
            95..=99 => Sky::Storm,
            _ => Sky::Cloudy,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weather {
    pub celsius: i32,
    pub sky: Sky,
}

/// Asks a place service roughly where this connection is, then a weather service about that place.
pub fn fetch() -> Option<Weather> {
    let (lat, lon) = get("get.geojs.io", "/v1/ip/geo.json")
        .and_then(|body| place(&body))
        .or_else(|| place(&get("ipwho.is", "/")?))?;
    // Two digits are about a kilometre: enough for weather, too little to point at a home.
    let path = format!(
        "/v1/forecast?latitude={lat:.2}&longitude={lon:.2}&current=temperature_2m,weather_code"
    );
    forecast(&get("api.open-meteo.com", &path)?)
}

fn place(body: &str) -> Option<(f64, f64)> {
    let json: Value = serde_json::from_str(body).ok()?;
    let read = |key: &str| {
        let value = json.get(key)?;
        value
            .as_f64()
            .or_else(|| value.as_str()?.trim().parse().ok())
            .filter(|n: &f64| n.is_finite())
    };
    Some((read("latitude")?, read("longitude")?))
}

fn forecast(body: &str) -> Option<Weather> {
    let json: Value = serde_json::from_str(body).ok()?;
    let current = json.get("current")?;
    Some(Weather {
        celsius: current.get("temperature_2m")?.as_f64()?.round() as i32,
        sky: Sky::from_code(current.get("weather_code")?.as_u64()?),
    })
}

struct Net(*mut c_void);

impl Net {
    fn new(handle: *mut c_void) -> Option<Self> {
        (!handle.is_null()).then_some(Self(handle))
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        // SAFETY: the handle is not null and closed once.
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

fn get(host: &str, path: &str) -> Option<String> {
    const LIMIT: usize = 64 * 1024;
    // SAFETY: handles live until the end of the function; buffers are passed with their lengths.
    unsafe {
        let access = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let session = Net::new(WinHttpOpen(w!("WinZ-Bar"), access, None, None, 0))?;
        let _ = WinHttpSetTimeouts(session.0, 4000, 4000, 4000, 5000);
        let server = Net::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let request = Net::new(WinHttpOpenRequest(
            server.0,
            w!("GET"),
            &HSTRING::from(path),
            None,
            None,
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        let mut out = Vec::new();
        let mut buffer = [0u8; 4096];
        while out.len() < LIMIT {
            let mut n = 0;
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut n,
            )
            .ok()?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buffer[..n as usize]);
        }
        String::from_utf8(out).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_forecast() {
        let body = r#"{"current":{"temperature_2m":28.6,"weather_code":61}}"#;
        let weather = forecast(body).expect("weather");
        assert_eq!((weather.celsius, weather.sky), (29, Sky::Rain));
        assert_eq!(forecast("{}"), None);
        assert_eq!(Sky::from_code(95), Sky::Storm);
        assert_eq!(Sky::from_code(3), Sky::Cloudy);
    }

    #[test]
    fn reads_places_written_as_text_or_number() {
        let text = r#"{"latitude":"10.5","longitude":"106.25"}"#;
        assert_eq!(place(text), Some((10.5, 106.25)));
        let number = r#"{"latitude":21.5,"longitude":105.75}"#;
        assert_eq!(place(number), Some((21.5, 105.75)));
        assert_eq!(place(r#"{"latitude":"x"}"#), None);
    }
}
