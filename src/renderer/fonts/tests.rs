use super::*;
use crate::{TextStyle, text::ResolvedTextStyle};
use bevy::{asset::Handle, text::DEFAULT_FONT_DATA};
use grafo::cosmic_text::{Buffer, Metrics, Shaping};
use std::iter;

fn empty_fonts() -> Fonts {
    Fonts {
        system: FontSystem::new_with_locale_and_db("en-US".into(), fontdb::Database::new()),
        assets: HashMap::default(),
        initialized: false,
        families: Families::default(),
    }
}

fn shape(fonts: &mut Fonts, handle: &Handle<Font>) -> fontdb::ID {
    let style = TextStyle::new()
        .font(handle)
        .bold()
        .italic(true)
        .resolve(&ResolvedTextStyle::default());
    let mut buffer = Buffer::new_empty(Metrics::new(16., 22.));
    let attrs = fonts.attrs(&style.layout);
    buffer.set_text("A", &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(&mut fonts.system, false);
    buffer.layout_runs().next().unwrap().glyphs[0].font_id
}

#[test]
fn handles_choose_exact_faces_across_reload_even_for_duplicate_families() {
    let mut assets = Assets::default();
    let first = assets.add(Font::from_bytes(DEFAULT_FONT_DATA.to_vec()));
    let second = assets.add(Font::from_bytes(DEFAULT_FONT_DATA.to_vec()));
    let mut fonts = empty_fonts();
    assert!(fonts.update(&assets, iter::empty()));
    let a = shape(&mut fonts, &first);
    let b = shape(&mut fonts, &second);
    assert_ne!(a, b);
    assert_eq!(a, fonts.assets[&first.id()].id);
    assert_eq!(b, fonts.assets[&second.id()].id);

    let id = first.id();
    assets
        .insert(id, Font::from_bytes(DEFAULT_FONT_DATA.to_vec()))
        .unwrap();
    assert!(fonts.update(&assets, [AssetEvent::Modified { id }].iter()));
    assert!(fonts.system.db().face(a).is_none());
    assert_ne!(shape(&mut fonts, &first), a);
    assert_eq!(shape(&mut fonts, &second), b);
    assert!(!fonts.update(&assets, iter::empty()));
}

#[test]
fn lists_retry_earlier_sources_when_fonts_change() {
    let mut assets = Assets::default();
    let font = Font::from_bytes(DEFAULT_FONT_DATA.to_vec());
    let mut db = fontdb::Database::new();
    let face = AssetFace::load(&mut db, &font).unwrap();
    let name = &db.face(face.id).unwrap().families[0].0;
    let css = format!("'Missing, Font', \"{name}\", monospace");
    let source = FontSource::list([
        FontSource::Handle(assets.reserve_handle()),
        FontSource::list([FontSource::families(css)]),
        FontSource::Generic(GenericFontFamily::Fantasy),
    ]);
    let style = TextStyle::new()
        .font(source)
        .resolve(&ResolvedTextStyle::default());
    let mut fonts = empty_fonts();
    fonts.update(&assets, iter::empty());
    assert_eq!(fonts.attrs(&style.layout).family, Family::Monospace);
    let handle = assets.add(font);
    let id = handle.id();
    fonts.update(&assets, [AssetEvent::Added { id }].iter());
    assert_eq!(fonts.attrs(&style.layout).family, Family::Name(name));
    assert_eq!(
        fonts.attrs(&style.layout).weight,
        db.face(face.id).unwrap().weight
    );
    assets.remove(id);
    fonts.update(&assets, [AssetEvent::Removed { id }].iter());
    assert_eq!(fonts.attrs(&style.layout).family, Family::Monospace);
}
