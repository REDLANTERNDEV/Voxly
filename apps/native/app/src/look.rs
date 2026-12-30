//! Colours, icons and fonts. Their values are exported to `web::look` and `web::icons`;
//! this only hands them to GPUI.

use std::borrow::Cow;

use gpui::{
    AssetSource, Background, BoxShadow, Fill, Hsla, Result, Rgba, SharedString, Svg, prelude::*,
    px, rgba, svg,
};

use crate::web::{icons::FILES, look as web};
pub use web::Look;

/// `0xRRGGBBAA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour(pub u32);

impl Colour {
    pub const NONE: Self = Self(0);

    /// Without the opacity, for Windows.
    pub fn rgb(self) -> u32 {
        self.0 >> 8
    }

    pub fn faded(self, opacity: f32) -> Hsla {
        Hsla::from(self).opacity(opacity)
    }

    /// `share` of this over `other`, as opaque as this was. The web fades a disabled
    /// control as one picture; GPUI would fade each layer, and show those below it.
    pub fn over(self, other: Self, share: f32) -> Self {
        let channel = |shift: u32| {
            let of = |colour: Self| (colour.0 >> shift & 0xff) as f32;
            ((of(self) * share + of(other) * (1. - share)).round() as u32) << shift
        };
        Self(channel(24) | channel(16) | channel(8) | (self.0 & 0xff))
    }

    /// With `share` of its saturation, as the web's `saturate` filter leaves it.
    pub fn saturated(self, share: f32) -> Self {
        let [red, green, blue] = [24, 16, 8].map(|shift| (self.0 >> shift & 0xff) as f32);
        let grey = 0.213 * red + 0.715 * green + 0.072 * blue;
        let channel = |colour: f32| (grey + (colour - grey) * share).round() as u32;
        Self(channel(red) << 24 | channel(green) << 16 | channel(blue) << 8 | (self.0 & 0xff))
    }
}

impl From<Colour> for Rgba {
    fn from(colour: Colour) -> Self {
        rgba(colour.0)
    }
}

impl From<Colour> for Hsla {
    fn from(colour: Colour) -> Self {
        rgba(colour.0).into()
    }
}

impl From<Colour> for Background {
    fn from(colour: Colour) -> Self {
        rgba(colour.0).into()
    }
}

impl From<Colour> for Fill {
    fn from(colour: Colour) -> Self {
        rgba(colour.0).into()
    }
}

#[derive(Clone, Copy)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub colour: Colour,
}

impl From<Shadow> for BoxShadow {
    fn from(shadow: Shadow) -> Self {
        // CSS blurs over twice the distance GPUI is given.
        BoxShadow::new(px(shadow.x), px(shadow.y), shadow.colour.into())
            .blur_radius(px(shadow.blur / 2.))
    }
}

/// The name of a file in `web/icons`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon(pub &'static str);

impl Icon {
    /// In one colour. GPUI does not hand an icon the colour of the text around it.
    pub fn draw(self, size: f32, colour: impl Into<Hsla>) -> Svg {
        svg()
            .path(self.path())
            .size(px(size))
            .flex_none()
            .text_color(colour)
    }

    pub fn path(self) -> SharedString {
        self.0.into()
    }
}

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let file = FILES.iter().find(|(name, _)| *name == path);
        Ok(file.map(|(_, svg)| Cow::Borrowed(*svg)))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(FILES.iter().map(|(name, _)| (*name).into()).collect())
    }
}

/// The fonts of this computer that the web client would use on it. Voxly ships none.
#[derive(Clone)]
pub struct Fonts {
    pub text: SharedString,
    pub heading: SharedString,
    pub code: SharedString,
}

impl Fonts {
    pub fn among(installed: &[String]) -> Self {
        let first = |stack: &[&'static str]| {
            let found = stack
                .iter()
                .find(|family| installed.iter().any(|name| name == *family));
            // The name GPUI gives to the font of the system.
            SharedString::from(*found.unwrap_or(&".SystemUIFont"))
        };
        Self {
            text: first(web::FONT_BODY),
            heading: first(web::FONT_DISPLAY),
            code: first(web::FONT_MONO),
        }
    }
}

/// The place in the palette of a colour as the server names it.
#[cfg_attr(not(any(debug_assertions, feature = "lab")), allow(dead_code))]
pub fn role_colour(name: Option<&str>) -> Option<usize> {
    let name = name?;
    web::ROLE_COLOURS
        .iter()
        .position(|(known, _)| *known == name)
}

/// Everything a member's name can stand on.
#[cfg(any(test, debug_assertions, feature = "lab"))]
pub fn surfaces(look: &Look) -> [(&'static str, Colour); 8] {
    [
        ("surface", look.surface),
        ("bg", look.bg),
        ("surface_warm", look.surface_warm),
        ("surface_2", look.surface_2),
        ("rail_bg", look.rail_bg),
        ("rail_surface", look.rail_surface),
        ("member_row_hover", look.member_row_hover),
        ("message_hover", look.message_hover),
    ]
}

/// Which of the web client's colours an Account has.
fn colour_of(account: &str) -> usize {
    let hash = account.encode_utf16().fold(0x811c_9dc5_u32, |hash, unit| {
        (hash ^ u32::from(unit)).wrapping_mul(0x0100_0193)
    });
    hash as usize % web::AVATARS.len()
}

/// What an Account's letter avatar is filled with.
pub fn avatar_colour(account: &str) -> Colour {
    web::AVATARS[colour_of(account)]
}

/// Behind the avatar at the top of a card.
pub fn banner_colour(look: &Look, account: &str) -> Colour {
    web::BANNERS[colour_of(account)].over(look.graphite_a, 0.62)
}

/// The letter on an avatar.
pub fn initial(name: &str) -> String {
    let first = name.trim().chars().next().unwrap_or('V');
    first.to_uppercase().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::sounds;

    fn channels(colour: Colour) -> [f32; 4] {
        [24, 16, 8, 0].map(|shift| (colour.0 >> shift & 0xff) as f32 / 255.)
    }

    /// As WCAG 2 counts it, of `text` on `ground` lying on `under`.
    fn contrast(text: Colour, ground: Colour, under: Colour) -> f32 {
        let [_, _, _, share] = channels(ground);
        let light = |colour: Colour, share: f32| {
            let mix = |index: usize| {
                let value = channels(colour)[index] * share + channels(under)[index] * (1. - share);
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * mix(0) + 0.7152 * mix(1) + 0.0722 * mix(2)
        };
        let (text, ground) = (light(text, 1.), light(ground, share));
        (text.max(ground) + 0.05) / (text.min(ground) + 0.05)
    }

    #[test]
    fn contrast_is_counted_as_wcag_does() {
        let (black, white) = (Colour(0x0000_00ff), Colour(0xffff_ffff));
        assert!((contrast(black, white, white) - 21.).abs() < 0.01);
        // The grey that is known to pass on white by a hair.
        assert!((contrast(Colour(0x7676_76ff), white, white) - 4.54).abs() < 0.01);
        let half_black = Colour(0x0000_0080);
        assert!((contrast(black, half_black, white) - 5.28).abs() < 0.05);
    }

    #[test]
    fn a_name_in_a_role_colour_can_be_read_on_every_surface() {
        for (theme, look) in [("light", &web::LIGHT), ("dark", &web::DARK)] {
            let selected = [("selected", look.selected_fill)];
            assert_eq!(look.role_names.len(), web::ROLE_COLOURS.len());
            for (name, ground) in surfaces(look).into_iter().chain(selected) {
                for under in [look.surface, look.rail_bg, look.bg] {
                    for (index, text) in look.role_names.iter().enumerate() {
                        let contrast = contrast(*text, ground, under);
                        let role = web::ROLE_COLOURS[index].0;
                        assert!(contrast >= 4.5, "{role} on {name}, {theme}: {contrast}");
                    }
                }
            }
        }
    }

    #[test]
    fn avatars_have_the_colours_of_the_web_client() {
        for (account, index) in web::AVATAR_CASES {
            assert_eq!(avatar_colour(account), web::AVATARS[*index], "{account}");
        }
        assert_eq!(initial(" şule"), "Ş");
        assert_eq!(initial(""), "V");
    }

    #[test]
    fn every_icon_and_sound_is_whole() {
        for (name, svg) in FILES {
            let svg = std::str::from_utf8(svg).unwrap();
            assert!(
                svg.contains("<svg") && svg.trim_end().ends_with("</svg>"),
                "{name}"
            );
            assert!(Icons.load(name).unwrap().is_some(), "{name}");
        }
        for sound in sounds::ALL {
            assert_eq!((&sound[..4], &sound[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
        }
    }

    #[test]
    fn the_first_installed_font_is_taken() {
        let last = web::FONT_MONO.last().unwrap();
        let fonts = Fonts::among(&["Unrelated".into(), (*last).into()]);
        assert_eq!(fonts.code.as_ref(), *last);
        assert_eq!(Fonts::among(&[]).text.as_ref(), ".SystemUIFont");
    }
}
