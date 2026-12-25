//! Which part of the config file runs.

use std::collections::BTreeSet;

use super::ServiceSpec;

#[cfg(test)]
mod tests;

/// Nothing chosen means every service.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub services: Vec<String>,
    pub groups: Vec<String>,
}

impl Selection {
    /// Keeps the chosen services and everything they depend on. Expects and keeps the start order.
    pub fn apply(&self, mut specs: Vec<ServiceSpec>) -> Result<Vec<ServiceSpec>, String> {
        if *self == Self::default() {
            return Ok(specs);
        }
        let mut wanted = self.chosen_names(&specs)?;
        for spec in specs.iter().rev() {
            if wanted.contains(&spec.name) {
                wanted.extend(spec.depends_on.iter().cloned());
            }
        }
        specs.retain(|spec| wanted.contains(&spec.name));
        Ok(specs)
    }

    fn chosen_names(&self, specs: &[ServiceSpec]) -> Result<BTreeSet<String>, String> {
        let mut names = BTreeSet::new();
        for name in &self.services {
            if !specs.iter().any(|spec| spec.name == *name) {
                return Err(format!("--only: there is no service {name:?}"));
            }
            names.insert(name.clone());
        }
        for group in &self.groups {
            let members = specs.iter().filter(|spec| spec.groups.contains(group));
            let members: Vec<String> = members.map(|spec| spec.name.clone()).collect();
            if members.is_empty() {
                return Err(format!("--group: no service is in the group {group:?}"));
            }
            names.extend(members);
        }
        Ok(names)
    }
}
