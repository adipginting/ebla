use gpui::{Rgba, rgb};

/// The light and dark color roles from DESIGN.md, ready for GPUI styling.
#[derive(Clone, Copy)]
pub struct Palette {
    pub surface: Rgba,
    pub surface_container: Rgba,
    pub on_surface: Rgba,
    pub on_surface_variant: Rgba,
    pub outline: Rgba,
    pub primary: Rgba,
    pub on_primary: Rgba,
    pub primary_container: Rgba,
    pub on_primary_container: Rgba,
    pub error: Rgba,
    pub on_error: Rgba,
    pub error_container: Rgba,
    pub on_error_container: Rgba,
}

impl Palette {
    pub fn resolve(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    pub fn light() -> Self {
        Self {
            surface: rgb(0xFAF7F0),
            surface_container: rgb(0xF1ECDF),
            on_surface: rgb(0x2B2822),
            on_surface_variant: rgb(0x6A6458),
            outline: rgb(0xCBC3B4),
            primary: rgb(0x8A4E31),
            on_primary: rgb(0xFFFFFF),
            primary_container: rgb(0xF4DCCF),
            on_primary_container: rgb(0x3C1D0F),
            error: rgb(0xB3261E),
            on_error: rgb(0xFFFFFF),
            error_container: rgb(0xFDE7E4),
            on_error_container: rgb(0x5C1310),
        }
    }

    pub fn dark() -> Self {
        Self {
            surface: rgb(0x16140F),
            surface_container: rgb(0x211E18),
            on_surface: rgb(0xEAE4D7),
            on_surface_variant: rgb(0xBDB5A5),
            outline: rgb(0x3B352C),
            primary: rgb(0xE9B49A),
            on_primary: rgb(0x4A2415),
            primary_container: rgb(0x6B3A22),
            on_primary_container: rgb(0xF7DCCF),
            error: rgb(0xF2B8B5),
            on_error: rgb(0x601410),
            error_container: rgb(0x8C1D18),
            on_error_container: rgb(0xFCE4E1),
        }
    }
}
