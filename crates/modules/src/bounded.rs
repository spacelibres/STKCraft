use serde::{Deserialize, Deserializer, de};
use serde_json::json;
use stkcraft_trace::function_result;

/// Bound nested project and interval arrays without trusting the input size hint.
pub fn bounded_items<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(d: D) -> Result<Vec<T>, D::Error> {
    struct List<T, const LIMIT: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const LIMIT: usize> de::Visitor<'de> for List<T, LIMIT> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            let r = write!(f, "a list with up to {LIMIT} entries");
            function_result("modules::bounded::List::expecting", || json!({"input":{"limit":LIMIT},"output":{"formatted":r.is_ok()}}));
            r
        }
        fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut entries = Vec::new();
            let r = (|| {
                while entries.len() < LIMIT {
                    let Some(item) = seq.next_element()? else { return Ok(()) };
                    entries.push(item);
                }
                if seq.next_element::<de::IgnoredAny>()?.is_some() {
                    return Err(de::Error::custom("too many project entries"));
                }
                Ok(())
            })();
            function_result(
                "modules::bounded::List::visit_seq",
                || json!({"input":{"limit":LIMIT},"output":{"entries":entries.len()},"error":r.is_err()}),
            );
            r.map(|()| entries)
        }
    }
    let r = d.deserialize_seq(List::<T, N>(std::marker::PhantomData));
    function_result(
        "modules::bounded::bounded_items",
        || json!({"input":{"limit":N},"output":{"entries":r.as_ref().ok().map(Vec::len)},"error":r.is_err()}),
    );
    r
}
