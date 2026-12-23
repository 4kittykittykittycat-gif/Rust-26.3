//! Realms Secure Mode in the hub (RealmGuard.java in the 1.14.4 game): every packet of a guest who hasn't
//! logged in passes here first. State and passwords: `crate::realm_guard`.
use super::*;
use crate::realm_guard::{self as guard, LOGIN_TICKS, MAX_TRIES, Waiting};

fn colored(text: &str, color: &str) -> Tag {
    Tag::compound([("text", string(text)), ("color", string(color))])
}
const TOOLS: &str = "Realm tools: /realm kick <name>, /realm ban <name>, /realm unban <name>, /realm reset <name>";

impl Hub {
    fn realm_say(&self, i: usize, text: &str, color: &str) {
        self.guests[i].send(&C::SystemChat(play::SystemChat {
            content: colored(text, color),
            overlay: false,
        }));
    }
    /// Say it to the host, who plays through memory.
    fn realm_tell_host(&self, text: &str, color: &str) {
        if let Some(i) = self.guests.iter().position(|g| g.memory) {
            self.realm_say(i, text, color);
        }
    }
    /// A guest from outside who still has to log in.
    fn realm_blocked(&self, i: usize) -> bool {
        let g = &self.guests[i];
        !g.memory && guard::with(|s| s.secure && !s.authed.contains(&g.conn))
    }
    fn realm_prompt(&self, i: usize) {
        let registered = guard::with(|s| s.registered(&self.guests[i].name));
        let text = if registered {
            "This realm is in secure mode. Log in with /login <password>"
        } else {
            "This realm is in secure mode. Make an account with /register <password> <password>"
        };
        self.realm_say(i, text, "gold");
    }

    /// Once per server tick: the Players & Bans screen's presses, and guests who are still to log in.
    pub(super) fn realm_tick(&mut self) {
        if !guard::with(|s| s.open) {
            return;
        }
        while let Some(command) = guard::with(|s| s.commands.pop_front()) {
            self.realm_host_command(&command);
        }
        let conns: Vec<u32> = self.guests.iter().map(|g| g.conn).collect();
        let names = self.guests.iter().filter(|g| !g.memory && g.placed && g.left_reason.is_empty());
        let names: Vec<String> = names.map(|g| g.name.clone()).collect();
        guard::with(|s| {
            s.guests = names;
            s.waiting.retain(|c, _| conns.contains(c));
            s.authed.retain(|c| conns.contains(c));
        });
        for i in 0..self.guests.len() {
            let g = &self.guests[i];
            if !g.placed || !g.left_reason.is_empty() || !self.realm_blocked(i) {
                continue;
            }
            let (conn, position) = (g.conn, g.position);
            let ticks = guard::with(|s| {
                let w = s.waiting.entry(conn).or_insert(Waiting { position, ticks: 0, tries: 0, last_hold: 0 });
                w.ticks += 1;
                w.ticks
            });
            if ticks == 1 {
                let registered = guard::with(|s| s.registered(&self.guests[i].name));
                let g = &self.guests[i];
                g.send(&C::SetTitlesAnimation(play::TitlesAnimation { fade_in: 10, stay: 70, fade_out: 20 }));
                g.send(&C::SetSubtitleText(play::Text {
                    text: string(if registered { "/login <password>" } else { "/register <password> <password>" }),
                }));
                g.send(&C::SetTitleText(play::Text { text: colored("Secure realm", "gold") }));
                self.realm_prompt(i);
            } else if ticks > LOGIN_TICKS {
                self.kick(conn, string("You took too long to log in."));
            } else if ticks.is_multiple_of(200) {
                self.realm_prompt(i);
            }
        }
    }

    /// A packet before anything else sees it: back when it may go on, `None` once it is dealt with (a login
    /// command, or something a guest who hasn't logged in may not do).
    pub(super) fn realm_packet(&mut self, i: usize, packet: S) -> Option<S> {
        if !guard::with(|s| s.open) {
            return Some(packet);
        }
        let command = match &packet {
            S::ChatCommand(c) => Some(c.command.trim().to_owned()),
            S::ChatCommandSigned(c) => Some(c.command.trim().to_owned()),
            _ => None,
        };
        if let Some(command) = &command
            && self.realm_command(i, command)
        {
            return None;
        }
        if !self.realm_blocked(i) {
            return Some(packet);
        }
        match packet {
            // What keeps the connection and the world on their screen going.
            S::AcceptTeleportation(_)
            | S::PlayerLoaded(_)
            | S::ChunkBatchReceived(_)
            | S::ClientInformation(_)
            | S::ClientTickEnd(_)
            | S::KeepAlive(_)
            | S::Pong(_)
            | S::ChatAck(_)
            | S::ChatSessionUpdate(_)
            | S::RecipeBookChangeSettings(_) => Some(packet),
            S::MovePlayerPos(_) | S::MovePlayerPosRot(_) => {
                self.realm_hold(i);
                None
            }
            S::Chat(_) | S::ChatCommand(_) | S::ChatCommandSigned(_) => {
                self.realm_prompt(i);
                None
            }
            // Acknowledged, so their client puts back what it already drew.
            S::PlayerAction(p) => {
                self.ack(self.guests[i].conn, p.sequence);
                None
            }
            S::UseItemOn(p) => {
                self.ack(self.guests[i].conn, p.sequence);
                None
            }
            _ => None,
        }
    }

    /// Movement while not logged in: back to where they joined. The client answers every correction with a
    /// move of its own, so correcting each move would bounce packets without end: a few a second are enough.
    fn realm_hold(&mut self, i: usize) {
        let conn = self.guests[i].conn;
        let to = guard::with(|s| {
            let w = s.waiting.get_mut(&conn)?;
            (w.ticks >= w.last_hold + 5).then(|| {
                w.last_hold = w.ticks;
                w.position
            })
        });
        if let Some(to) = to
            && self.guests[i].awaiting_teleport.is_none()
        {
            self.teleport(i, Some(to));
        }
    }

    fn realm_pass(&mut self, i: usize, message: &str) {
        let conn = self.guests[i].conn;
        guard::with(|s| {
            s.authed.insert(conn);
            s.waiting.remove(&conn);
        });
        self.guests[i].send(&C::ClearTitles(play::Bool1 { value: true }));
        self.realm_say(i, message, "green");
    }

    /// `/register`, `/login`, `/changepassword` and the host's `/realm`: true when the command was one of them.
    fn realm_command(&mut self, i: usize, command: &str) -> bool {
        let words: Vec<&str> = command.split_whitespace().collect();
        let verb = words.first().map(|w| w.to_ascii_lowercase()).unwrap_or_default();
        let secure = guard::with(|s| s.secure);
        if self.guests[i].memory {
            if verb == "realm" {
                self.realm_host_command(words[1..].join(" ").as_str());
                return true;
            }
            if secure && matches!(verb.as_str(), "login" | "register" | "l" | "reg" | "changepassword") {
                self.realm_say(i, "You're the host, so you never need to log in.", "gray");
                return true;
            }
            return false;
        }
        if !secure {
            return false;
        }
        let (conn, name) = (self.guests[i].conn, self.guests[i].name.clone());
        let authed = guard::with(|s| s.authed.contains(&conn));
        let stored = guard::with(|s| s.account(&name));
        match verb.as_str() {
            "register" | "reg" => {
                if authed {
                    self.realm_say(i, "You're already logged in.", "gray");
                } else if stored.is_some() {
                    self.realm_say(i, "This name already has an account here. Use /login <password>", "red");
                } else if words.len() != 3 || words[1] != words[2] {
                    self.realm_say(i, "Usage: /register <password> <password> (type the same password twice)", "red");
                } else if let Some(bad) = guard::check_password(words[1], &name) {
                    self.realm_say(i, bad, "red");
                } else {
                    let hash = guard::hash(words[1]);
                    guard::with(|s| s.set_account(&name, hash));
                    self.realm_pass(i, "Account made. Next time, log in with /login <password>");
                }
            }
            "login" | "l" => {
                if authed {
                    self.realm_say(i, "You're already logged in.", "gray");
                } else if let Some(stored) = stored {
                    if words.len() != 2 {
                        self.realm_say(i, "Usage: /login <password>", "red");
                    } else if guard::matches(words[1], &stored) {
                        self.realm_pass(i, "Logged in. Welcome back!");
                    } else {
                        let tries = guard::with(|s| {
                            s.waiting.get_mut(&conn).map_or(MAX_TRIES, |w| {
                                w.tries += 1;
                                w.tries
                            })
                        });
                        if tries >= MAX_TRIES {
                            self.kick(conn, string("Wrong password too many times."));
                        } else {
                            let left = MAX_TRIES - tries;
                            let tries = if left == 1 { "try" } else { "tries" };
                            self.realm_say(i, &format!("Wrong password. {left} {tries} left."), "red");
                        }
                    }
                } else {
                    self.realm_say(i, "No account yet. Use /register <password> <password>", "red");
                }
            }
            "changepassword" => {
                if !authed {
                    self.realm_say(i, "Log in first.", "red");
                } else if words.len() != 3 {
                    self.realm_say(i, "Usage: /changepassword <old password> <new password>", "red");
                } else if !stored.is_some_and(|s| guard::matches(words[1], &s)) {
                    self.realm_say(i, "Your old password is wrong.", "red");
                } else if let Some(bad) = guard::check_password(words[2], &name) {
                    self.realm_say(i, bad, "red");
                } else {
                    let hash = guard::hash(words[2]);
                    guard::with(|s| s.set_account(&name, hash));
                    self.realm_say(i, "Password changed.", "green");
                }
            }
            _ => return false,
        }
        true
    }

    /// Host tools: `kick|ban|unban|reset <name>`, from `/realm` or the Players & Bans screen.
    fn realm_host_command(&mut self, command: &str) {
        let mut words = command.split_whitespace();
        let verb = words.next().unwrap_or("").to_ascii_lowercase();
        let name: String = words.next().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if name.is_empty() {
            self.realm_tell_host(TOOLS, "gray");
            return;
        }
        let key = name.to_ascii_lowercase();
        let target = self.guests.iter().find(|g| !g.memory && g.name.eq_ignore_ascii_case(&name)).map(|g| g.conn);
        match verb.as_str() {
            "kick" => match target {
                Some(conn) => {
                    self.kick(conn, string("You were kicked by the host."));
                    self.realm_tell_host(&format!("Kicked {name}."), "yellow");
                }
                None => self.realm_tell_host(&format!("{name} isn't in your realm."), "red"),
            },
            "ban" => {
                guard::with(|s| {
                    s.banned.insert(key);
                    s.save();
                });
                if let Some(conn) = target {
                    self.kick(conn, string("You're banned from this realm."));
                }
                self.realm_tell_host(&format!("Banned {name}. They can't join this world's realm anymore."), "yellow");
            }
            "unban" => {
                let was = guard::with(|s| {
                    let was = s.banned.remove(&key);
                    s.save();
                    was
                });
                if was {
                    self.realm_tell_host(&format!("Unbanned {name}."), "green");
                } else {
                    self.realm_tell_host(&format!("{name} isn't banned."), "gray");
                }
            }
            "reset" => {
                if guard::with(|s| s.reset(&key)) {
                    self.realm_tell_host(
                        &format!("Reset {name}'s login. Next time they join they make a new password with /register."),
                        "green",
                    );
                    if let Some(i) = self.guests.iter().position(|g| Some(g.conn) == target) {
                        self.realm_say(i, "The host reset your login. Next time you join, use /register again.", "gold");
                    }
                } else {
                    self.realm_tell_host(&format!("{name} doesn't have a login on this world."), "gray");
                }
            }
            _ => self.realm_tell_host(TOOLS, "gray"),
        }
    }
}
