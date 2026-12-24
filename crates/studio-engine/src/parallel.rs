//! Work that is spread over the processor's cores, where a program may.

/// Does the same with every item, and gives the results in their order. Nothing
/// for those that went wrong.
pub fn each<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<Option<R>> {
    if cfg!(target_family = "wasm") {
        // Browsers have no threads for it.
        return items.iter().map(|it| Some(work(it))).collect();
    }
    std::thread::scope(|scope| {
        let work = &work;
        let running: Vec<_> = items
            .iter()
            .map(|it| scope.spawn(move || work(it)))
            .collect();
        running.into_iter().map(|it| it.join().ok()).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::each;

    #[test]
    fn keeps_the_order() {
        assert_eq!(each(&[1, 2, 3], |it| it * 2), [Some(2), Some(4), Some(6)]);
    }
}
