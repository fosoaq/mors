//! Which account the game is started with. Horizon's program starts it only with a signed-in
//! Microsoft account that owns Minecraft; the game then plays as the account that is current in
//! the shared list (`mors_core::share`), a token or an offline name too.

use crate::{
    cli::{self, Cli},
    flow::NEEDS_MICROSOFT,
};
use mors_core::share::{Account, AccountKind, Accounts, Shared};

/// A UUID as the shared list writes it: 32 hex digits.
pub fn plain(uuid: &str) -> String {
    uuid.chars().filter(char::is_ascii_hexdigit).collect::<String>().to_ascii_lowercase()
}

/// The shared list's id of a Microsoft account.
pub fn microsoft_id(uuid: &str) -> String {
    format!("ms:{}", plain(uuid))
}

/// The shared account's entry among the program's, when it is a Microsoft one.
pub fn in_program<'a>(list: &'a [cli::Account], account: &Account) -> Option<&'a cli::Account> {
    let uuid = account.uuid.as_ref().filter(|_| account.kind == AccountKind::Microsoft)?;
    list.iter().find(|a| plain(&a.uuid) == plain(uuid))
}

/// The Microsoft account to start the game with: the current one, else the one used last, else any;
/// one whose sign-in is over only when there is no other.
pub fn for_start<'a>(list: &'a [cli::Account], all: &Accounts) -> Option<&'a cli::Account> {
    let current = all.current.as_ref().and_then(|id| all.list.iter().find(|a| a.id == *id));
    if let Some(a) = current.and_then(|c| in_program(list, c)) {
        return Some(a);
    }
    let last = list.iter().find(|a| a.selected).filter(|a| !a.expired());
    last.or_else(|| list.iter().find(|a| !a.expired())).or_else(|| list.iter().find(|a| a.selected)).or(list.first())
}

/// Whether the account authenticates with a Minecraft access token or Microsoft refresh token.
pub fn is_token(account: &Account) -> bool {
    matches!(account.kind, AccountKind::Access | AccountKind::Refresh { .. })
}

/// The token account to start the game with: the current one when it is a working token account,
/// else any working token account in the shared list.
pub fn token_for_start(all: &Accounts) -> Option<&Account> {
    let current = all.current.as_ref().and_then(|id| all.list.iter().find(|a| a.id == *id));
    if let Some(a) = current.filter(|a| is_token(a) && !a.ended) {
        return Some(a);
    }
    all.list.iter().find(|a| is_token(a) && !a.ended)
}

/// The name of whichever account can start the game right now: the current working token account,
/// else a signed-in Microsoft account, else any working token account.
pub fn playable_name(list: &[cli::Account], all: &Accounts) -> Option<String> {
    let current = all.current.as_ref().and_then(|id| all.list.iter().find(|a| a.id == *id));
    if let Some(a) = current.filter(|a| is_token(a) && !a.ended) {
        return Some(a.name.clone());
    }
    for_start(list, all).map(|a| a.name.clone()).or_else(|| token_for_start(all).map(|a| a.name.clone()))
}

/// Before the game starts: its Microsoft account selected in Horizon's program.
pub fn select_for_start(cli: &Cli, shared: &Shared) -> Result<(), String> {
    let list = cli.accounts()?;
    let chosen = for_start(&list, &shared.accounts()?).ok_or(NEEDS_MICROSOFT)?;
    if !chosen.selected {
        cli.select_account(&chosen.uuid)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(name: &str, uuid: &str, selected: bool, live: bool) -> cli::Account {
        let state = if live { "ready" } else { "expired" };
        cli::Account {
            name: name.into(),
            uuid: uuid.into(),
            selected,
            authentication: cli::Authentication { state: state.into(), message: String::new() },
        }
    }

    fn all(current: Option<Account>) -> Accounts {
        Accounts {
            current: current.as_ref().map(|a| a.id.clone()),
            list: current.into_iter().collect(),
            last_app: None,
        }
    }

    fn shared(kind: AccountKind, id: &str, uuid: Option<&str>) -> Account {
        Account {
            id: id.into(),
            name: "x".into(),
            uuid: uuid.map(str::to_owned),
            kind,
            expires: None,
            ended: false,
            proxy: None,
        }
    }

    const A: &str = "0000000000000000000000000000000a";
    const B: &str = "00000000-0000-0000-0000-00000000000B";

    #[test]
    fn the_current_microsoft_account_starts_the_game() {
        let list = [ms("A", A, true, true), ms("B", B, false, true)];
        let current = shared(AccountKind::Microsoft, &microsoft_id(B), Some(&plain(B)));
        assert_eq!(for_start(&list, &all(Some(current))).unwrap().name, "B");
    }

    #[test]
    fn behind_a_token_or_a_name_the_last_used_one_does() {
        let list = [ms("A", A, false, true), ms("B", B, true, true)];
        for current in
            [shared(AccountKind::Access, "token:c", Some("c")), shared(AccountKind::Offline, "offline:x", None)]
        {
            assert_eq!(for_start(&list, &all(Some(current))).unwrap().name, "B");
        }
        let list = [ms("A", A, false, true), ms("B", B, true, false)];
        assert_eq!(for_start(&list, &all(None)).unwrap().name, "A", "one that still works comes first");
    }

    #[test]
    fn without_a_microsoft_account_nothing_starts() {
        assert!(for_start(&[], &all(Some(shared(AccountKind::Offline, "offline:x", None)))).is_none());
    }

    #[test]
    fn a_working_token_account_starts_without_microsoft() {
        let token = shared(AccountKind::Access, "token:a", Some(A));
        let ended = Account { ended: true, ..shared(AccountKind::Access, "token:b", Some(B)) };
        assert_eq!(playable_name(&[], &all(Some(token.clone()))).as_deref(), Some("x"));
        assert_eq!(playable_name(&[], &all(Some(ended.clone()))), None);

        let mixed = Accounts {
            current: Some("offline:o".into()),
            list: vec![shared(AccountKind::Offline, "offline:o", None), ended, token],
            last_app: None,
        };
        assert_eq!(token_for_start(&mixed).map(|a| a.id.as_str()), Some("token:a"));
        assert_eq!(playable_name(&[], &mixed).as_deref(), Some("x"));
    }
}
