use crate::text::TextLayout;
use bevy::{
    asset::{AssetEvent, AssetId, Assets, uuid::Uuid},
    platform::collections::{HashMap, HashSet},
    prelude::warn,
    text::{Font, FontSource, GenericFontFamily, GenericFontFamily::*},
};
use grafo::cosmic_text::{Attrs, Family, FamilyOwned, FontSystem, Style, Weight, fontdb};
use std::mem;
use thiserror::Error;

fn generic(family: GenericFontFamily) -> Family<'static> {
    match family {
        Serif | UiSerif | FangSong | Math => Family::Serif,
        Cursive => Family::Cursive,
        Fantasy => Family::Fantasy,
        Monospace | UiMonospace => Family::Monospace,
        SansSerif | UiSansSerif | SystemUi | UiRounded | Emoji => Family::SansSerif,
    }
}

fn families(list: &str) -> impl Iterator<Item = Family<'_>> {
    let mut quote = None;
    list.split(move |c| {
        match quote {
            Some(q) if q == c => quote = None,
            None if matches!(c, '\'' | '"') => quote = Some(c),
            None if c == ',' => return true,
            _ => {}
        }
        false
    })
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .map(|name| {
        if let Some(quote @ ('\'' | '"')) = name.chars().next()
            && let Some(literal) = name.strip_prefix(quote).and_then(|s| s.strip_suffix(quote))
        {
            return Family::Name(literal);
        }
        match name.to_ascii_lowercase().as_str() {
            "serif" | "ui-serif" | "math" | "fangsong" => Family::Serif,
            "sans-serif" | "system-ui" | "ui-sans-serif" | "ui-rounded" | "emoji" => {
                Family::SansSerif
            }
            "monospace" | "ui-monospace" => Family::Monospace,
            "cursive" => Family::Cursive,
            "fantasy" => Family::Fantasy,
            _ => Family::Name(name),
        }
    })
}

#[derive(Debug, Error)]
#[error("the font file contains no usable face")]
struct InvalidFont;

struct AssetFace {
    id: fontdb::ID,
    alias: String,
}

impl AssetFace {
    fn load(db: &mut fontdb::Database, font: &Font) -> Result<Self, InvalidFont> {
        let bytes = font.data.clone().into_raw_parts().0;
        let ids = db.load_font_source(fontdb::Source::Binary(bytes));
        let face = ids.first().and_then(|id| db.face(*id)).cloned();
        for id in ids {
            db.remove_face(id);
        }
        let mut face = face.ok_or(InvalidFont)?;
        let language = face.families.first().ok_or(InvalidFont)?.1;
        // Family names can collide across files and with installed system fonts.
        let alias = Uuid::new_v4().to_string();
        face.families.push((alias.clone(), language));
        Ok(Self {
            id: db.push_face_info(face),
            alias,
        })
    }
}

#[derive(Default)]
struct Families {
    weights: HashMap<(FamilyOwned, Weight, Style), Option<Weight>>,
}

pub(super) struct Fonts {
    pub(super) system: FontSystem,
    assets: HashMap<AssetId<Font>, AssetFace>,
    initialized: bool,
    families: Families,
}

impl Fonts {
    pub(super) fn new() -> Self {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let locale = sys_locale::get_locale().unwrap_or_else(|| "en-US".into());
        Self {
            system: FontSystem::new_with_locale_and_db(locale, db),
            assets: HashMap::default(),
            initialized: false,
            families: Families::default(),
        }
    }

    pub(super) fn update<'a>(
        &mut self,
        assets: &Assets<Font>,
        events: impl Iterator<Item = &'a AssetEvent<Font>>,
    ) -> bool {
        let mut changed = HashSet::<AssetId<Font>>::default();
        if !self.initialized {
            changed.extend(assets.ids());
            self.initialized = true;
        }
        for event in events {
            match event {
                AssetEvent::Added { id }
                | AssetEvent::Modified { id }
                | AssetEvent::Removed { id } => {
                    changed.insert(*id);
                }
                AssetEvent::Unused { .. } | AssetEvent::LoadedWithDependencies { .. } => {}
            }
        }
        if changed.is_empty() {
            return false;
        }
        // Keep the same database so replacement faces cannot reuse retained glyph IDs.
        let mut db = mem::take(self.system.db_mut());
        for id in changed {
            if let Some(old) = self.assets.remove(&id) {
                db.remove_face(old.id);
            }
            if let Some(font) = assets.get(id) {
                match AssetFace::load(&mut db, font) {
                    Ok(face) => {
                        self.assets.insert(id, face);
                    }
                    Err(error) => warn!("Could not load UI font {id}: {error}"),
                }
            }
        }
        self.system = FontSystem::new_with_locale_and_db(self.system.locale().to_owned(), db);
        self.families.weights.clear();
        true
    }

    pub(super) fn attrs<'a>(&'a mut self, layout: &'a TextLayout) -> Attrs<'a> {
        let attrs = Attrs::new()
            .weight(Weight(layout.weight.0))
            .style(if layout.italic {
                Style::Italic
            } else {
                Style::Normal
            });
        self.families
            .resolve(&mut self.system, &self.assets, &layout.font, attrs.clone())
            .unwrap_or(attrs)
    }
}

// Cosmic Text skips a static face unless the weight matches. A variable face
// accepts any weight on its axis, even when fontdb only reports the default.
fn face_weight(system: &mut FontSystem, id: fontdb::ID, requested: Weight) -> Option<Weight> {
    let default = system.db().face(id)?.weight;
    if requested == default {
        return Some(default);
    }
    let font = system.get_font(id, default)?;
    let variations = font.as_swash().variations();
    let Some(axis) = variations.find_by_tag(u32::from_be_bytes(*b"wght")) else {
        return Some(default);
    };
    let weight = f32::from(requested.0)
        .max(axis.min_value())
        .min(axis.max_value());
    Some(Weight(weight.round() as u16))
}

impl Families {
    fn family<'a>(
        &mut self,
        system: &mut FontSystem,
        family: Family<'a>,
        attrs: Attrs<'a>,
    ) -> Option<Attrs<'a>> {
        let key = (FamilyOwned::new(family), attrs.weight, attrs.style);
        let weight = self.weights.entry(key).or_insert_with(|| {
            let id = system.db().query(&fontdb::Query {
                families: &[family],
                weight: attrs.weight,
                style: attrs.style,
                ..Default::default()
            })?;
            face_weight(system, id, attrs.weight)
        });
        if weight.is_none() && matches!(family, Family::Name(_)) {
            return None;
        }
        let selected = weight.unwrap_or(attrs.weight);
        Some(attrs.family(family).weight(selected))
    }

    fn resolve<'a>(
        &mut self,
        system: &mut FontSystem,
        assets: &'a HashMap<AssetId<Font>, AssetFace>,
        source: &'a FontSource,
        attrs: Attrs<'a>,
    ) -> Option<Attrs<'a>> {
        match source {
            FontSource::Handle(handle) => {
                let asset = assets.get(&handle.id())?;
                let weight = face_weight(system, asset.id, attrs.weight)?;
                let face = system.db().face(asset.id)?;
                Some(
                    attrs
                        .family(Family::Name(&asset.alias))
                        .weight(weight)
                        .style(face.style)
                        .stretch(face.stretch),
                )
            }
            FontSource::Family(name) => self.family(system, Family::Name(name), attrs),
            FontSource::Families(list) => {
                families(list).find_map(|family| self.family(system, family, attrs.clone()))
            }
            FontSource::Generic(font) => self.family(system, generic(*font), attrs),
            FontSource::List(list) => list
                .iter()
                .find_map(|source| self.resolve(system, assets, source, attrs.clone())),
        }
    }
}

#[cfg(test)]
mod tests;
