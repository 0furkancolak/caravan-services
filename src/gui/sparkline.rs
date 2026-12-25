//! The small curves of CPU and memory in a node.

#[cfg(test)]
mod tests;

/// Heights between 0 and 1, scaled to the largest value but at least to `full_scale`,
/// so that a service that does nothing has a flat curve.
pub fn heights(values: impl Iterator<Item = f32> + Clone, full_scale: f32) -> Vec<f32> {
    let largest = values.clone().fold(full_scale, f32::max);
    values.map(|value| value / largest).collect()
}
