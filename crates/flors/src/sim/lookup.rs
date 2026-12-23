//! Finding and removing a model's packages by name, type or file name, as FloPy's
//! `MFModel.get_package` and `remove_package` do. Child packages (time series, observations
//! attached to a package) are searched too, each listed before its parent as in FloPy.
use super::Model;
use crate::package::Package;

/// Where a package sits: its name-file position, then child positions.
type PackagePath = Vec<usize>;

fn walk(p: &Package, path: PackagePath, out: &mut Vec<PackagePath>) {
    for (i, child) in p.children.iter().enumerate() {
        let mut c = path.clone();
        c.push(i);
        walk(child, c, out);
    }
    out.push(path);
}

impl Model {
    fn at(&self, path: &[usize]) -> &Package {
        let mut p = &self.packages[path[0]];
        for &i in &path[1..] {
            p = &p.children[i];
        }
        p
    }

    fn at_mut(&mut self, path: &[usize]) -> &mut Package {
        let mut p = &mut self.packages[path[0]];
        for &i in &path[1..] {
            p = &mut p.children[i];
        }
        p
    }

    /// Paths of the packages `key` names, searched as FloPy's `get_package` searches:
    /// package name, then type (every package of it), then file name, then the start of a
    /// package name. Case is ignored.
    fn find_all(&self, key: &str) -> Vec<PackagePath> {
        let k = key.to_ascii_lowercase();
        let names: Vec<String> = self
            .package_names()
            .iter()
            .map(|n| n.to_ascii_lowercase())
            .collect();
        if let Some(i) = names.iter().position(|n| *n == k) {
            return vec![vec![i]];
        }
        let mut all = Vec::new();
        for (i, package) in self.packages.iter().enumerate() {
            walk(package, vec![i], &mut all);
        }
        let of_type: Vec<PackagePath> = all
            .iter()
            .filter(|p| self.at(p).package_type() == k)
            .cloned()
            .collect();
        if !of_type.is_empty() {
            return of_type;
        }
        if let Some(p) = all
            .iter()
            .find(|p| self.at(p).fname.eq_ignore_ascii_case(key))
        {
            return vec![p.clone()];
        }
        let prefix = names.iter().position(|n| n.starts_with(&k));
        prefix.map(|i| vec![i]).into_iter().collect()
    }

    /// The package `key` names (package name, type, file name or start of a name); the first
    /// one when a type has several, like FloPy's `get_package`.
    pub fn get_package(&self, key: &str) -> Option<&Package> {
        self.find_all(key).first().map(|p| self.at(p))
    }

    /// [`Model::get_package`], to change the package.
    pub fn get_package_mut(&mut self, key: &str) -> Option<&mut Package> {
        let p = self.find_all(key).into_iter().next()?;
        Some(self.at_mut(&p))
    }

    /// Every package `key` names: all packages of a type, or the one package of a name or
    /// file name. FloPy's `get_package` returns this list when a type has several.
    pub fn get_packages(&self, key: &str) -> Vec<&Package> {
        self.find_all(key).iter().map(|p| self.at(p)).collect()
    }

    /// Remove every package `key` names (all of a type) with its child packages, and return
    /// them. A child package leaves its parent. FloPy 3.12.0 means to do the same but skips
    /// every second package of a type, as it removes from the list it walks.
    pub fn remove_package(&mut self, key: &str) -> Vec<Package> {
        let mut paths = self.find_all(key);
        // Later positions first, so earlier paths stay valid while removing.
        paths.sort_unstable_by(|a, b| b.cmp(a));
        let mut out: Vec<Package> = paths
            .into_iter()
            .map(|p| match p.split_last() {
                Some((&i, [])) => self.packages.remove(i),
                Some((&i, parent)) => self.at_mut(parent).children.remove(i),
                None => unreachable!("paths are never empty"),
            })
            .collect();
        out.reverse();
        out
    }

    /// Give the package `key` names a new file name; false when no package matches.
    pub fn update_package_filename(&mut self, key: &str, fname: &str) -> bool {
        match self.get_package_mut(key) {
            Some(p) => {
                p.fname = fname.into();
                true
            }
            None => false,
        }
    }
}
