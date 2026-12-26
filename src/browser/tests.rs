use super::*;

#[test]
fn an_address_stays_one_argument() {
    let address = "http://127.0.0.1:3000/a?b=1&c=2";
    assert_eq!(command(address).get_args().last(), Some(address.as_ref()));
}
