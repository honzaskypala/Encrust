//! Reads a type out of nothing, writing down every field and enum value its `Deserialize`
//! asks for: what an `Option` or an empty list of a sample would hide is asked for too.

use std::collections::{BTreeMap, BTreeSet};

use serde::de::value::{Error, StrDeserializer};
use serde::de::{
    DeserializeOwned, DeserializeSeed, Deserializer, EnumAccess, IntoDeserializer, MapAccess,
    SeqAccess, VariantAccess, Visitor,
};

/// Passes over a type before giving up: each one tries a value of an enum not tried yet.
const MOST_PASSES: usize = 1000;

#[derive(Default)]
struct Tracer {
    lines: BTreeSet<String>,
    /// How many values of each enum were tried, by its name and values.
    tried: BTreeMap<String, usize>,
    /// Whether this pass tried a value for the first time.
    fresh: bool,
    /// The type read last, which the field holding it is written down with.
    kind: String,
    /// The field offered last, and those that turned out to be another's second name.
    offered: String,
    aliases: BTreeSet<String>,
}

/// Every field and enum value `T` reads, a line each, sorted.
pub fn shape_of<T: DeserializeOwned>() -> Result<Vec<String>, Error> {
    let mut tracer = Tracer::default();
    for _ in 0..MOST_PASSES {
        tracer.fresh = false;
        match T::deserialize(&mut tracer) {
            Ok(_) if !tracer.fresh => return Ok(tracer.lines.into_iter().collect()),
            Ok(_) => {}
            // Two names of one field: serde lists both and takes only one at a time.
            Err(error) if error.to_string().starts_with("duplicate field") => {
                let alias = tracer.offered.clone();
                tracer.lines.insert(format!("{alias}: a second name"));
                tracer.aliases.insert(alias);
            }
            Err(error) => return Err(error),
        }
    }
    Err(serde::de::Error::custom("an enum never ran out of values"))
}

/// Answers a plain value with a stand-in, noting its type.
macro_rules! plain {
    ($($method:ident $visit:ident $value:expr, $kind:literal;)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            $kind.clone_into(&mut self.kind);
            visitor.$visit($value)
        }
    )*};
}

impl<'de> Deserializer<'de> for &mut Tracer {
    type Error = Error;

    plain! {
        deserialize_bool visit_bool false, "bool";
        deserialize_i8 visit_i8 1, "i8";
        deserialize_i16 visit_i16 1, "i16";
        deserialize_i32 visit_i32 1, "i32";
        deserialize_i64 visit_i64 1, "i64";
        deserialize_u8 visit_u8 1, "u8";
        deserialize_u16 visit_u16 1, "u16";
        deserialize_u32 visit_u32 1, "u32";
        deserialize_u64 visit_u64 1, "u64";
        deserialize_f32 visit_f32 1.0, "f32";
        deserialize_f64 visit_f64 1.0, "f64";
        deserialize_char visit_char 'a', "char";
        deserialize_str visit_str "a", "string";
        deserialize_string visit_str "a", "string";
        deserialize_bytes visit_bytes b"a", "bytes";
        deserialize_byte_buf visit_bytes b"a", "bytes";
    }

    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(serde::de::Error::custom(format!(
            "{} holds a type that reads whatever it is given, which no trace can follow",
            self.offered
        )))
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let value = visitor.visit_some(&mut *self)?;
        self.kind.push('?');
        Ok(value)
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        "null".clone_into(&mut self.kind);
        visitor.visit_unit()
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let value = visitor.visit_seq(Items(&mut *self, 1))?;
        self.kind = format!("[{}]", self.kind);
        Ok(value)
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, Error> {
        let value = visitor.visit_seq(Items(&mut *self, len))?;
        self.kind = format!("[{}; {len}]", self.kind);
        Ok(value)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_tuple(len, visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let value = visitor.visit_map(Items(&mut *self, 1))?;
        self.kind = format!("{{{}}}", self.kind);
        Ok(value)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let value = visitor.visit_map(Fields::of(self, name.to_owned(), fields))?;
        name.clone_into(&mut self.kind);
        Ok(value)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let tried = self
            .tried
            .entry(format!("{name} {variants:?}"))
            .or_default();
        let variant = variants.get(*tried).copied();
        if variant.is_some() {
            *tried += 1;
            self.fresh = true;
        }
        let variant = variant.or(variants.first().copied()).unwrap_or_default();
        let value =
            visitor.visit_enum(Variant(&mut *self, format!("{name}::{variant}"), variant))?;
        name.clone_into(&mut self.kind);
        Ok(value)
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_unit()
    }
}

/// So many items of a list, or entries of a map, still to be read.
struct Items<'a>(&'a mut Tracer, usize);

impl<'de> SeqAccess<'de> for Items<'_> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        if self.1 == 0 {
            return Ok(None);
        }
        self.1 -= 1;
        seed.deserialize(&mut *self.0).map(Some)
    }
}

impl<'de> MapAccess<'de> for Items<'_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        self.next_element_seed(seed)
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, Error> {
        seed.deserialize(&mut *self.0)
    }
}

/// The fields of `owner` still to be read.
struct Fields<'a> {
    tracer: &'a mut Tracer,
    owner: String,
    left: std::slice::Iter<'static, &'static str>,
    field: String,
}

impl<'a> Fields<'a> {
    fn of(tracer: &'a mut Tracer, owner: String, fields: &'static [&'static str]) -> Self {
        Self {
            tracer,
            owner,
            left: fields.iter(),
            field: String::new(),
        }
    }
}

impl<'de> MapAccess<'de> for Fields<'_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        for name in self.left.by_ref() {
            let field = format!("{}.{name}", self.owner);
            if self.tracer.aliases.contains(&field) {
                continue;
            }
            self.tracer.offered.clone_from(&field);
            self.field = field;
            let key: StrDeserializer<'_, Error> = (*name).into_deserializer();
            return seed.deserialize(key).map(Some);
        }
        Ok(None)
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, Error> {
        let value = seed.deserialize(&mut *self.tracer)?;
        let line = format!("{}: {}", self.field, self.tracer.kind);
        self.tracer.lines.insert(line);
        Ok(value)
    }
}

/// One value of an enum, by its full name and its own.
struct Variant<'a>(&'a mut Tracer, String, &'static str);

impl<'de> EnumAccess<'de> for Variant<'_> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<(T::Value, Self), Error> {
        let name: StrDeserializer<'_, Error> = self.2.into_deserializer();
        Ok((seed.deserialize(name)?, self))
    }
}

impl<'de> VariantAccess<'de> for Variant<'_> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        self.0.lines.insert(self.1);
        Ok(())
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        let value = seed.deserialize(&mut *self.0)?;
        let line = format!("{}: {}", self.1, self.0.kind);
        self.0.lines.insert(line);
        Ok(value)
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, Error> {
        let value = (&mut *self.0).deserialize_tuple(len, visitor)?;
        let line = format!("{}: {}", self.1, self.0.kind);
        self.0.lines.insert(line);
        Ok(value)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_map(Fields::of(self.0, self.1, fields))
    }
}
