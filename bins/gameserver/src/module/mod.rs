//! Features that a pack can switch on and off. The engine knows them only through [`ServerModule`].

pub(crate) mod ladder;

use std::any::Any;
use std::sync::Arc;

use jx_role::GoddessClient;

use crate::listen::World;

/// A command of a player who is logged in.
pub(crate) struct Call<'a> {
    pub args: &'a [&'a str],
}

/// The parts of the engine that a module can use. A module writes only the functions that it needs.
///
/// A module keeps its own state. The lock order of the server is `accounts`, `trades`, `teams`,
/// `ground_items`, and `accounts`, `npcs`, `ground_items`.
pub(crate) trait ServerModule: Any + Send + Sync {
    /// The name of the module in `pack.json`.
    fn id(&self) -> &'static str;

    /// The first words of the lines that this module answers.
    fn commands(&self) -> &'static [&'static str] {
        &[]
    }

    fn command(&self, _world: &World, _call: &Call) -> String {
        UNKNOWN.to_string()
    }

    /// Called once when the server starts with Goddess.
    fn start(&self, _goddess: &Arc<GoddessClient>) {}
}

/// The answer to a command that does not exist, or that belongs to a module that is off.
const UNKNOWN: &str = "fail unknown\n";

/// Every module of the server. This order is also the order in which they run.
fn all() -> Vec<Box<dyn ServerModule>> {
    vec![Box::new(ladder::LadderModule::default())]
}

/// The modules that are on.
#[derive(Default)]
pub(crate) struct Modules(Vec<Box<dyn ServerModule>>);

impl Modules {
    /// Switches on the modules that a pack names.
    pub fn of_pack(ids: &[String]) -> Result<Self, String> {
        Self::choose(all(), ids)
    }

    fn choose(all: Vec<Box<dyn ServerModule>>, ids: &[String]) -> Result<Self, String> {
        if let Some(id) = ids.iter().find(|id| all.iter().all(|module| module.id() != id.as_str())) {
            return Err(format!("modules: there is no module {id}"));
        }
        let on: Vec<_> = all.into_iter().filter(|module| ids.iter().any(|id| id == module.id())).collect();
        for (i, module) in on.iter().enumerate() {
            for name in module.commands() {
                if let Some(other) = on[..i].iter().find(|other| other.commands().contains(name)) {
                    return Err(format!("modules: {} and {} both have the command {name}", other.id(), module.id()));
                }
            }
        }
        Ok(Self(on))
    }

    pub fn start(&self, goddess: &Arc<GoddessClient>) {
        for module in &self.0 {
            module.start(goddess);
        }
    }

    /// Answers a line that is not a command of the engine.
    pub fn command(&self, world: &World, name: &str, account: Option<&str>, args: &[&str]) -> String {
        let Some(module) = self.0.iter().find(|module| module.commands().contains(&name)) else {
            return UNKNOWN.to_string();
        };
        if account.is_none() {
            return "fail login first\n".to_string();
        }
        module.command(world, &Call { args })
    }

    /// The modules of the pack `jx`.
    #[cfg(test)]
    pub fn of_jx() -> Self {
        let pack = jx_data::Pack::open(jx_data::original_pack_dir()).expect("packs/jx");
        Self::of_pack(&pack.modules).expect("modules of packs/jx")
    }

    #[cfg(test)]
    pub fn get<M: ServerModule>(&self) -> Option<&M> {
        self.0.iter().find_map(|module| (module.as_ref() as &dyn Any).downcast_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(&'static str, &'static [&'static str]);

    impl ServerModule for Fake {
        fn id(&self) -> &'static str {
            self.0
        }

        fn commands(&self) -> &'static [&'static str] {
            self.1
        }
    }

    fn choose(ids: &[&str]) -> Result<Vec<&'static str>, String> {
        let all: Vec<Box<dyn ServerModule>> =
            vec![Box::new(Fake("a", &["go"])), Box::new(Fake("b", &["stop"])), Box::new(Fake("c", &["go"]))];
        let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        Modules::choose(all, &ids).map(|on| on.0.iter().map(|module| module.id()).collect())
    }

    #[test]
    fn a_pack_chooses_modules_and_the_code_keeps_their_order() {
        assert_eq!(choose(&[]).unwrap(), Vec::<&str>::new());
        assert_eq!(choose(&["b", "a"]).unwrap(), ["a", "b"]);
    }

    #[test]
    fn a_wrong_choice_of_modules_is_an_error() {
        assert_eq!(choose(&["a", "x"]).unwrap_err(), "modules: there is no module x");
        assert_eq!(choose(&["a", "c"]).unwrap_err(), "modules: a and c both have the command go");
    }

    #[test]
    fn the_pack_of_the_original_game_switches_on_every_module() {
        let ids = |modules: &[Box<dyn ServerModule>]| modules.iter().map(|module| module.id()).collect::<Vec<_>>();
        assert_eq!(ids(&Modules::of_jx().0), ids(&all()));
    }
}
