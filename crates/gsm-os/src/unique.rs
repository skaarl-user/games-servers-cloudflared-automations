use std::{
    hash::{BuildHasher, RandomState},
    process,
};

/// A name that no other start of the software uses.
///
/// This name is not a secret. The access rights protect each object that uses it.
pub(crate) fn name() -> String {
    // The operating system supplies the random keys of `RandomState`.
    format!("{:016x}", RandomState::new().hash_one(process::id()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_name_is_different() {
        let names: std::collections::BTreeSet<_> = (0..100).map(|_| super::name()).collect();
        assert_eq!(names.len(), 100);
    }
}
