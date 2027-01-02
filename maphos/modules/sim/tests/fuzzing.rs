/// A short round with the same bytes each time. The long one is `maphos/check fuzz sim`.
#[test]
fn random_words_and_logs() {
    wire::chance::seeded(3_000, 300, sim::fuzz);
}
