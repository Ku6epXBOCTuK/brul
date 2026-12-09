pub struct Place {
    pub name: &'static str,
    pub country: &'static str,
}

pub struct Now {
    pub temp: f32,
    pub feels: f32,
    pub humidity: u32,
    pub wind: u32,
    pub uv: u32,
    pub code: u32,
}

pub struct Hour {
    pub label: String,
    pub temp: f32,
    pub code: u32,
    pub chance: u32,
}

pub struct Day {
    pub label: &'static str,
    pub high: f32,
    pub low: f32,
    pub code: u32,
    pub chance: u32,
}

pub struct Forecast {
    pub place: Place,
    pub now: Now,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
    pub nowcast: Vec<f32>,
}

pub fn sample() -> Forecast {
    let hour_temps = [
        9.0, 8.0, 8.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 15.0, 16.0, 16.0, 15.0, 14.0,
        13.0, 12.0, 11.0, 11.0, 10.0, 10.0, 9.0, 9.0,
    ];
    let hour_codes = [
        1, 1, 0, 0, 1, 1, 2, 2, 2, 3, 2, 2, 2, 3, 2, 2, 1, 1, 0, 0, 1, 2, 61, 61,
    ];
    let hour_chances = [
        0, 0, 0, 0, 5, 10, 10, 20, 20, 25, 10, 10, 10, 30, 25, 20, 10, 10, 5, 5, 10, 20, 70, 70,
    ];
    let hours = (0..24)
        .zip(hour_temps)
        .zip(hour_codes)
        .zip(hour_chances)
        .map(|(((index, temp), code), chance)| Hour {
            label: format!("{index:02}"),
            temp,
            code,
            chance,
        })
        .collect();

    let day_labels = [
        "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed",
    ];
    let highs = [15.0, 14.0, 13.0, 16.0, 15.0, 13.0, 12.0, 14.0, 15.0, 16.0];
    let lows = [7.0, 8.0, 6.0, 7.0, 8.0, 6.0, 5.0, 6.0, 8.0, 9.0];
    let codes = [2, 61, 3, 0, 2, 3, 63, 1, 2, 0];
    let chances = [10, 70, 25, 0, 10, 30, 80, 5, 10, 0];
    let days = day_labels
        .into_iter()
        .zip(highs)
        .zip(lows)
        .zip(codes)
        .zip(chances)
        .map(|((((label, high), low), code), chance)| Day {
            label,
            high,
            low,
            code,
            chance,
        })
        .collect();

    Forecast {
        place: Place {
            name: "Amsterdam",
            country: "NL",
        },
        now: Now {
            temp: 11.0,
            feels: 10.0,
            humidity: 78,
            wind: 16,
            uv: 3,
            code: 2,
        },
        hours,
        days,
        nowcast: vec![0.0, 0.0, 0.1, 0.3, 0.4, 0.2, 0.1, 0.0],
    }
}

pub fn condition(code: u32) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mainly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61..=67 => "Rain",
        71..=77 => "Snow",
        80..=82 => "Showers",
        95..=99 => "Thunder",
        _ => "Unknown",
    }
}

pub fn icon_code(code: u32) -> &'static str {
    match code {
        0 | 1 => "sun",
        2 => "partly",
        3 | 45 | 48 => "cloud",
        51..=57 | 61..=67 | 80..=82 => "rain",
        71..=77 => "snow",
        95..=99 => "storm",
        _ => "cloud",
    }
}
