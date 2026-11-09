use std::collections::BTreeMap;
use std::path::Path;

use orchestator_core::domain::AgentUsage;
use orchestator_core::ports::PricingTable;
use orchestator_core::{CoreError, CoreResult};
use serde::Deserialize;

/// Precios por defecto (USD por millón de tokens). Fuente: tabla de precios de la
/// API, caché del 2026-10-06. Los de caché de claude-haiku-5-5 son estimados.
pub const DEFAULT_PRICING_TOML: &str = r#"# Precios de Orchestator en USD por millón de tokens (equivalente API estimado).
# Edítalo para ajustarlos: los cambios se aplican a los tokens nuevos.
# Claves: id exacto del modelo, o un prefijo terminado en "*" (gana el más largo).
# Fuente: tabla de precios de la API (caché 2026-10-06). Los valores de caché de
# claude-haiku-5-5 son una estimación (1.25x / 2x / 0.1x la entrada).

[models."claude-fable-5-1"]
input = 10.0
output = 50.0
cache_write_5m = 12.5
cache_write_1h = 20.0
cache_read = 0.25

[models."claude-opus-5-5"]
input = 4.0
output = 20.0
cache_write_5m = 5.0
cache_write_1h = 8.0
cache_read = 0.20

[models."claude-opus-*"]
input = 5.0
output = 25.0
cache_write_5m = 6.25
cache_write_1h = 10.0
cache_read = 0.50

[models."claude-sonnet-5-5"]
input = 2.0
output = 10.0
cache_write_5m = 2.5
cache_write_1h = 4.0
cache_read = 0.20

[models."claude-sonnet-*"]
input = 3.0
output = 15.0
cache_write_5m = 3.75
cache_write_1h = 6.0
cache_read = 0.30

[models."claude-haiku-5-5"]
input = 0.10
output = 0.50
cache_write_5m = 0.125
cache_write_1h = 0.20
cache_read = 0.01

[models."claude-haiku-*"]
input = 1.0
output = 5.0
cache_write_5m = 1.25
cache_write_1h = 2.0
cache_read = 0.10
"#;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct ModelPrice {
    pub input: f64,
    pub output: f64,
    pub cache_write_5m: f64,
    pub cache_write_1h: f64,
    pub cache_read: f64,
}

#[derive(Deserialize)]
struct PricingFile {
    models: BTreeMap<String, ModelPrice>,
}

pub struct TomlPricing {
    models: BTreeMap<String, ModelPrice>,
}

impl TomlPricing {
    pub fn parse(text: &str) -> CoreResult<Self> {
        let file: PricingFile = toml::from_str(text)
            .map_err(|e| CoreError::Validation(format!("pricing.toml inválido: {e}")))?;
        Ok(Self {
            models: file.models,
        })
    }

    pub fn defaults() -> Self {
        Self::parse(DEFAULT_PRICING_TOML).expect("la tabla de precios por defecto es válida")
    }

    /// Lee `path`. Si no existe lo crea con los valores por defecto; si está corrupto
    /// lo deja intacto y usa los valores por defecto. Nunca falla.
    pub fn load_or_create(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).unwrap_or_else(|e| {
                eprintln!("{e}; se usan los precios por defecto");
                Self::defaults()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Err(e) = std::fs::write(path, DEFAULT_PRICING_TOML) {
                    eprintln!("no se pudo crear {}: {e}", path.display());
                }
                Self::defaults()
            }
            Err(e) => {
                eprintln!(
                    "no se pudo leer {}: {e}; se usan los precios por defecto",
                    path.display()
                );
                Self::defaults()
            }
        }
    }

    fn lookup(&self, model: &str) -> Option<&ModelPrice> {
        if let Some(price) = self.models.get(model) {
            return Some(price);
        }
        self.models
            .iter()
            .filter_map(|(key, price)| {
                let prefix = key.strip_suffix('*')?;
                model.starts_with(prefix).then_some((prefix.len(), price))
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, price)| price)
    }
}

impl PricingTable for TomlPricing {
    fn price(&self, u: &AgentUsage) -> Option<f64> {
        let p = self.lookup(&u.model)?;
        let micro = u.input as f64 * p.input
            + u.output as f64 * p.output
            + u.cache_read as f64 * p.cache_read
            + u.cache_write_5m as f64 * p.cache_write_5m
            + u.cache_write_1h as f64 * p.cache_write_1h;
        Some(micro / 1_000_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use orchestator_core::domain::SessionId;

    fn usage(model: &str, input: i64, output: i64, read: i64, w5m: i64, w1h: i64) -> AgentUsage {
        AgentUsage {
            session_id: SessionId::new(),
            message_id: "m".into(),
            model: model.into(),
            input,
            output,
            cache_read: read,
            cache_write_5m: w5m,
            cache_write_1h: w1h,
            sidechain: false,
            cost_usd: 0.0,
            priced: false,
            ts: Utc::now(),
        }
    }

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn defaults_price_opus_5_5_exactly() {
        let p = TomlPricing::defaults();
        let cost = p
            .price(&usage(
                "claude-opus-5-5",
                1_000_000,
                1_000_000,
                1_000_000,
                1_000_000,
                1_000_000,
            ))
            .unwrap();
        assert!(approx(cost, 4.0 + 20.0 + 0.20 + 5.0 + 8.0), "{cost}");
    }

    #[test]
    fn falls_back_to_the_longest_matching_prefix() {
        let p = TomlPricing::parse(
            r#"
            [models."claude-*"]
            input = 1.0
            output = 1.0
            cache_write_5m = 1.0
            cache_write_1h = 1.0
            cache_read = 1.0
            [models."claude-opus-*"]
            input = 5.0
            output = 25.0
            cache_write_5m = 6.25
            cache_write_1h = 10.0
            cache_read = 0.5
            "#,
        )
        .unwrap();
        let opus = p
            .price(&usage("claude-opus-4-8", 1_000_000, 0, 0, 0, 0))
            .unwrap();
        assert!(approx(opus, 5.0));
        let other = p
            .price(&usage("claude-sonnet-5", 1_000_000, 0, 0, 0, 0))
            .unwrap();
        assert!(approx(other, 1.0));
    }

    #[test]
    fn unknown_model_has_no_price() {
        assert_eq!(
            TomlPricing::defaults().price(&usage("gpt-x", 10, 10, 0, 0, 0)),
            None
        );
    }

    #[test]
    fn invalid_toml_is_an_error() {
        assert!(TomlPricing::parse("models = 3").is_err());
    }

    #[test]
    fn load_or_create_writes_defaults_and_reads_custom_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pricing.toml");
        let created = TomlPricing::load_or_create(&path);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            DEFAULT_PRICING_TOML
        );
        assert!(
            created
                .price(&usage("claude-opus-5-5", 1, 0, 0, 0, 0))
                .is_some()
        );

        std::fs::write(
            &path,
            "[models.\"x\"]\ninput = 2.0\noutput = 0.0\ncache_write_5m = 0.0\ncache_write_1h = 0.0\ncache_read = 0.0\n",
        )
        .unwrap();
        let custom = TomlPricing::load_or_create(&path);
        assert!(approx(
            custom.price(&usage("x", 1_000_000, 0, 0, 0, 0)).unwrap(),
            2.0
        ));
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pricing.toml");
        std::fs::write(&path, "esto no es toml [").unwrap();
        let p = TomlPricing::load_or_create(&path);
        assert!(p.price(&usage("claude-opus-5-5", 1, 0, 0, 0, 0)).is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "esto no es toml [");
    }
}
