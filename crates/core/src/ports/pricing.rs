use crate::domain::AgentUsage;

/// Tabla de precios: costo en USD de un mensaje, o `None` si el modelo no tiene precio.
pub trait PricingTable: Send + Sync {
    fn price(&self, usage: &AgentUsage) -> Option<f64>;
}
