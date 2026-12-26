//! The people who use LabelForge here, and what each may do.
//!
//! Kept in `users.json` in the users folder, which several computers can
//! share. Passwords are stored as PBKDF2-HMAC-SHA256 hashes with a salt per
//! user. This keeps people to their own job inside LabelForge; it does not
//! stop someone who can change the files of the computer or the shared folder.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// From least to most: an operator prints, a designer also changes labels,
/// an approver also approves them, an administrator also changes settings,
/// printers and users.
pub const ROLES: [&str; 4] = ["operator", "designer", "approver", "admin"];

/// What a command needs.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Right {
    /// Also without logging in.
    None,
    Print,
    Design,
    Approve,
    Admin,
}

/// Rounds for new passwords. A test build uses few, to stay fast.
const ROUNDS: u32 = if cfg!(debug_assertions) { 2_000 } else { 600_000 };
const MIN_PASSWORD: usize = 4;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct User {
    pub name: String,
    pub role: String,
    salt: String,
    hash: String,
    rounds: u32,
}

impl User {
    pub fn can(&self, right: Right) -> bool {
        let level = match self.role.as_str() {
            "admin" => Right::Admin,
            "approver" => Right::Approve,
            "designer" => Right::Design,
            _ => Right::Print,
        };
        right <= level
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hash(password: &str, salt: &str, rounds: u32) -> String {
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), salt.as_bytes(), rounds.max(1), &mut out);
    hex(&out)
}

/// Compare without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// All users, sorted by name. No file = no users = everyone may do everything.
pub fn load(dir: &Path) -> Vec<User> {
    std::fs::read_to_string(dir.join("users.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(dir: &Path, users: &mut [User]) -> Result<(), String> {
    let err = |e: std::io::Error| format!("Cannot write the users in {}: {e}", dir.display());
    users.sort_by_key(|u| u.name.to_lowercase());
    std::fs::create_dir_all(dir).map_err(err)?;
    let tmp = dir.join("users.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(users).map_err(|e| e.to_string())?).map_err(err)?;
    std::fs::rename(&tmp, dir.join("users.json")).map_err(err)
}

fn is(u: &User, name: &str) -> bool {
    u.name.to_lowercase() == name.trim().to_lowercase()
}

/// The user, if the password is right.
pub fn check(dir: &Path, name: &str, password: &str) -> Result<User, String> {
    let all = load(dir);
    let found = all.iter().find(|u| is(u, name));
    // Do the work also for a name that does not exist, so that the time it
    // takes does not tell which names do.
    let (salt, want, rounds) = found.map_or(("none", "", ROUNDS), |u| (u.salt.as_str(), u.hash.as_str(), u.rounds));
    let got = hash(password, salt, rounds);
    match found {
        Some(u) if same(&got, want) => Ok(u.clone()),
        _ => Err("Wrong name or password".into()),
    }
}

fn set_password(u: &mut User, password: &str) -> Result<(), String> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(format!("A password needs at least {MIN_PASSWORD} characters"));
    }
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|e| format!("No random numbers: {e}"))?;
    u.salt = hex(&salt);
    u.rounds = ROUNDS;
    u.hash = hash(password, &u.salt, u.rounds);
    Ok(())
}

/// Add a user, or change the one called `old`. An empty password keeps the
/// one there is.
pub fn put(dir: &Path, old: &str, name: &str, role: &str, password: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the user a name".into());
    }
    if !ROLES.contains(&role) {
        return Err(format!("There is no role called '{role}'"));
    }
    let mut all = load(dir);
    let at = all.iter().position(|u| is(u, old));
    if all.iter().enumerate().any(|(i, u)| Some(i) != at && is(u, name)) {
        return Err(format!("There is already a user called {name}"));
    }
    let mut u = at.map(|i| all.remove(i)).unwrap_or_default();
    u.name = name.into();
    u.role = role.into();
    if !password.is_empty() || u.hash.is_empty() {
        set_password(&mut u, password)?;
    }
    all.push(u);
    if !all.iter().any(|u| u.role == "admin") {
        return Err(if all.len() == 1 { "The first user must be an administrator".into() } else { "There must be an administrator left".to_string() });
    }
    save(dir, &mut all)
}

/// Remove a user. The last administrator can only go when nobody else is left.
pub fn remove(dir: &Path, name: &str) -> Result<(), String> {
    let mut all = load(dir);
    all.retain(|u| !is(u, name));
    if !all.is_empty() && !all.iter().any(|u| u.role == "admin") {
        return Err("There must be an administrator left. Remove the other users first.".into());
    }
    save(dir, &mut all)
}

/// Change your own password.
pub fn change_password(dir: &Path, name: &str, old: &str, new: &str) -> Result<(), String> {
    check(dir, name, old).map_err(|_| "The old password is not right".to_string())?;
    let mut all = load(dir);
    let u = all.iter_mut().find(|u| is(u, name)).ok_or("No such user")?;
    set_password(u, new)?;
    save(dir, &mut all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn users_passwords_and_roles() {
        let dir = std::env::temp_dir().join(format!("lf-users-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(load(&dir).is_empty());
        assert!(put(&dir, "", "Olly", "operator", "1234").unwrap_err().contains("first user must be an administrator"));
        assert!(put(&dir, "", "Ada", "admin", "abc").unwrap_err().contains("at least 4"));
        put(&dir, "", "Ada", "admin", "s3cret pass").unwrap();
        put(&dir, "", "Olly", "operator", "1234").unwrap();
        put(&dir, "", "Dan", "designer", "draw!").unwrap();
        assert!(put(&dir, "", "ada ", "designer", "another").unwrap_err().contains("already a user"));
        assert!(put(&dir, "", "Eve", "boss", "another").unwrap_err().contains("no role"));
        assert_eq!(load(&dir).iter().map(|u| u.name.as_str()).collect::<Vec<_>>(), ["Ada", "Dan", "Olly"]);

        // The file has no passwords in it, and two users with one password differ.
        put(&dir, "", "Twin", "operator", "1234").unwrap();
        let text = std::fs::read_to_string(dir.join("users.json")).unwrap();
        assert!(!text.contains("1234") && !text.contains("s3cret"));
        let all = load(&dir);
        assert_ne!(all[3].hash, all[2].hash);

        assert_eq!(check(&dir, " ADA", "s3cret pass").unwrap().role, "admin");
        for (n, p) in [("Ada", "s3cret"), ("Ada", ""), ("Nobody", "s3cret pass"), ("", "")] {
            assert_eq!(check(&dir, n, p).unwrap_err(), "Wrong name or password");
        }

        // Rights go up with the role.
        let can = |n: &str, r| all.iter().find(|u| u.name == n).unwrap().can(r);
        assert!(can("Olly", Right::Print) && !can("Olly", Right::Design));
        assert!(can("Dan", Right::Design) && !can("Dan", Right::Approve));
        assert!(can("Ada", Right::Admin) && can("Ada", Right::Approve));

        // Rename and new role keep the password; a new password replaces it.
        put(&dir, "Dan", "Daniel", "approver", "").unwrap();
        assert!(check(&dir, "Daniel", "draw!").unwrap().can(Right::Approve));
        assert!(check(&dir, "Dan", "draw!").is_err());
        assert!(change_password(&dir, "Daniel", "wrong", "newer").unwrap_err().contains("old password"));
        change_password(&dir, "Daniel", "draw!", "newer").unwrap();
        assert!(check(&dir, "Daniel", "newer").is_ok() && check(&dir, "Daniel", "draw!").is_err());

        // There is always an administrator.
        assert!(put(&dir, "Ada", "Ada", "designer", "").unwrap_err().contains("administrator left"));
        assert!(remove(&dir, "Ada").unwrap_err().contains("administrator left"));
        for n in ["Olly", "Twin", "Daniel", "Ada"] {
            remove(&dir, n).unwrap();
        }
        assert!(load(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
