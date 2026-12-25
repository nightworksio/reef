use std::collections::BTreeMap;

use reef_model::{Locale, Role};

use super::{Person, Roles};
use crate::{Actor, By};

fn locale(tag: &str) -> Locale {
    tag.parse().unwrap()
}

fn roles(ids: &[&str]) -> Vec<Role> {
    ids.iter().map(|id| Role::new(*id)).collect()
}

#[test]
fn the_local_person_is_an_admin_of_every_locale() {
    let local = Person::local();
    assert_eq!(local.id, "local");
    for tag in ["nl", "de", "pt-BR"] {
        assert_eq!(local.roles.of(&locale(tag)), roles(&["admin"]));
    }
    assert_eq!(
        local.actor(&locale("nl")),
        Actor::Person {
            id: "local".to_owned(),
            roles: roles(&["admin"]),
        }
    );
    assert_eq!(
        local.actor(&locale("nl")).by(),
        By::Person("local".to_owned())
    );
}

#[test]
fn a_locale_adds_its_own_roles_to_those_held_everywhere_each_once() {
    let held = Roles {
        everywhere: roles(&["translator"]),
        locales: BTreeMap::from([
            (locale("nl"), roles(&["reviewer", "translator"])),
            (locale("de"), roles(&["legal"])),
        ]),
    };
    assert_eq!(held.of(&locale("nl")), roles(&["translator", "reviewer"]));
    assert_eq!(held.of(&locale("NL")), roles(&["translator", "reviewer"]));
    assert_eq!(held.of(&locale("de")), roles(&["translator", "legal"]));
    assert_eq!(held.of(&locale("fr")), roles(&["translator"]));
    assert_eq!(Roles::default().of(&locale("fr")), Vec::<Role>::new());
}
