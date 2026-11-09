use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::SessionId;

/// Uso de un mensaje del agente. `cost_usd`/`priced` los fija el núcleo al guardar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsage {
    pub session_id: SessionId,
    pub message_id: String,
    pub model: String,
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write_5m: i64,
    pub cache_write_1h: i64,
    pub sidechain: bool,
    pub cost_usd: f64,
    pub priced: bool,
    pub ts: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageTotals {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write_5m: i64,
    pub cache_write_1h: i64,
    pub cost_usd: f64,
    pub messages: i64,
    pub unpriced_messages: i64,
}

impl UsageTotals {
    pub fn add(&mut self, u: &AgentUsage) {
        self.input += u.input;
        self.output += u.output;
        self.cache_read += u.cache_read;
        self.cache_write_5m += u.cache_write_5m;
        self.cache_write_1h += u.cache_write_1h;
        self.cost_usd += u.cost_usd;
        self.messages += 1;
        if !u.priced {
            self.unpriced_messages += 1;
        }
    }

    pub fn from_usages(usages: &[AgentUsage]) -> Self {
        let mut totals = Self::default();
        for u in usages {
            totals.add(u);
        }
        totals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(id: &str, input: i64, priced: bool, cost: f64) -> AgentUsage {
        AgentUsage {
            session_id: SessionId::new(),
            message_id: id.into(),
            model: "m".into(),
            input,
            output: 2,
            cache_read: 3,
            cache_write_5m: 4,
            cache_write_1h: 5,
            sidechain: false,
            cost_usd: cost,
            priced,
            ts: DateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn totals_sum_every_field_and_count_unpriced() {
        let t = UsageTotals::from_usages(&[u("a", 10, true, 1.5), u("b", 1, false, 0.0)]);
        assert_eq!(
            t,
            UsageTotals {
                input: 11,
                output: 4,
                cache_read: 6,
                cache_write_5m: 8,
                cache_write_1h: 10,
                cost_usd: 1.5,
                messages: 2,
                unpriced_messages: 1,
            }
        );
    }

    #[test]
    fn empty_totals_are_zero() {
        assert_eq!(UsageTotals::from_usages(&[]), UsageTotals::default());
    }

    #[test]
    fn serializes_camel_case() {
        let v = serde_json::to_value(UsageTotals::default()).unwrap();
        assert!(v.get("cacheWrite5m").is_some());
        assert!(v.get("unpricedMessages").is_some());
        let v = serde_json::to_value(u("a", 1, true, 0.0)).unwrap();
        assert!(v.get("messageId").is_some());
    }
}
