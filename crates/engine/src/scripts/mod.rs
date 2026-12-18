//! Card scripts, one per card, grouped by deck/set in the files below.
//! Each file has `pub fn add(r: &mut Reg)`; every script names its card by full name.
//! `docs/SCRIPTING.md` explains the language; `docs/RULINGS.md` lists judgement calls.

use crate::catalog::norm_name;
use crate::script::Script;
use std::collections::HashMap;
use std::sync::OnceLock;

pub mod fix1;
pub mod fix2;
pub mod h;
pub mod meta1;
pub mod meta2;
pub mod meta3;
pub mod meta4;
pub mod meta5;
pub mod meta6;
pub mod ogn1;
pub mod ogn2;
pub mod ogn3;
pub mod ogs;
pub mod rad1;
pub mod rad2;
pub mod sfd1;
pub mod sfd2;
pub mod sfd3;
pub mod starter;
pub mod unl1;
pub mod unl2;
pub mod ven1;
pub mod ven2;

pub struct Reg(pub HashMap<String, Script>);
impl Reg {
    pub fn add(&mut self, name: &str, s: Script) {
        let k = norm_name(name);
        if self.0.insert(k, s).is_some() {
            panic!("card scripted twice: {name}");
        }
    }
}

pub fn registry() -> &'static HashMap<String, Script> {
    static R: OnceLock<HashMap<String, Script>> = OnceLock::new();
    R.get_or_init(|| {
        let mut r = Reg(HashMap::new());
        starter::add(&mut r);
        meta1::add(&mut r);
        meta2::add(&mut r);
        meta3::add(&mut r);
        meta4::add(&mut r);
        meta5::add(&mut r);
        meta6::add(&mut r);
        ogn1::add(&mut r);
        ogn2::add(&mut r);
        ogn3::add(&mut r);
        ogs::add(&mut r);
        sfd1::add(&mut r);
        sfd2::add(&mut r);
        sfd3::add(&mut r);
        unl1::add(&mut r);
        unl2::add(&mut r);
        ven1::add(&mut r);
        ven2::add(&mut r);
        rad1::add(&mut r);
        rad2::add(&mut r);
        fix1::add(&mut r);
        fix2::add(&mut r);
        r.0
    })
}
