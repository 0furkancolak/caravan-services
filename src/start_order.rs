use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

/// Service names mapped to the names they depend on. Every dependency must also be a key.
pub type Dependencies<'a> = BTreeMap<&'a str, Vec<&'a str>>;

/// Returns the names so that every service comes after its dependencies,
/// or the cycle as a path that begins and ends with the same name.
pub fn start_order<'a>(dependencies: &Dependencies<'a>) -> Result<Vec<&'a str>, Vec<&'a str>> {
    let mut visit = Visit { dependencies, path: Vec::new(), done: BTreeSet::new(), order: Vec::new() };
    for name in dependencies.keys() {
        visit.service(name)?;
    }
    Ok(visit.order)
}

struct Visit<'graph, 'a> {
    dependencies: &'graph Dependencies<'a>,
    path: Vec<&'a str>,
    done: BTreeSet<&'a str>,
    order: Vec<&'a str>,
}

impl<'a> Visit<'_, 'a> {
    fn service(&mut self, name: &'a str) -> Result<(), Vec<&'a str>> {
        if self.done.contains(name) {
            return Ok(());
        }
        if let Some(cycle_start) = self.path.iter().position(|visited| *visited == name) {
            let mut cycle = self.path.split_off(cycle_start);
            cycle.push(name);
            return Err(cycle);
        }
        self.path.push(name);
        for dependency in &self.dependencies[name] {
            self.service(dependency)?;
        }
        self.path.pop();
        self.done.insert(name);
        self.order.push(name);
        Ok(())
    }
}
