//! The tests. Each test has its own user, so all tests operate at the same time.

use std::{fs, os::unix::fs::symlink, thread::sleep, time::Duration};

use super::user::User;

type Test = (&'static str, fn());

pub const ALL: [Test; 10] = [
    ("a_person_can_use_a_server", a_person_can_use_a_server),
    ("a_backup_saves_a_world", a_backup_saves_a_world),
    (
        "a_failed_backup_stops_the_update",
        a_failed_backup_stops_the_update,
    ),
    (
        "a_changed_server_file_stops_the_start",
        a_changed_server_file_stops_the_start,
    ),
    (
        "a_server_that_fails_starts_again",
        a_server_that_fails_starts_again,
    ),
    (
        "a_server_survives_a_failed_daemon",
        a_server_survives_a_failed_daemon,
    ),
    (
        "a_signal_stops_the_servers_and_the_daemon",
        a_signal_stops_the_servers_and_the_daemon,
    ),
    (
        "an_incorrect_configuration_does_not_hide_a_server",
        an_incorrect_configuration_does_not_hide_a_server,
    ),
    (
        "shows_the_configuration_and_its_sources",
        shows_the_configuration_and_its_sources,
    ),
    (
        "the_user_must_accept_the_agreement",
        the_user_must_accept_the_agreement,
    ),
];

fn a_person_can_use_a_server() {
    let user = User::new();
    assert!(user.gsm("daemon status").contains("does not operate"));
    assert!(user.gsm("games").contains("terraria        Terraria\n"));
    assert!(
        user.refused("versions terraria")
            .contains("did not find Steam")
    );
    user.install_game([1, 4, 6, 2]);
    assert_eq!(user.gsm("versions terraria"), "1.4.6.2\n");

    assert!(
        user.gsm("create pals terraria")
            .contains("`gsm install pals`")
    );
    assert!(
        user.refused("create pals terraria")
            .contains("Use a different name")
    );
    assert!(user.refused("start pals").contains("Install it first"));
    assert!(user.gsm("install pals").contains("`gsm start pals`"));
    user.gsm(&format!("config set servers.pals.port {}", user.port));
    user.gsm("config set servers.pals.settings.max_players 3");
    let error = user.refused("config set servers.pals.settings.max_players 0");
    assert!(error.contains("Use a number from 1 to 255"), "{error}");
    let settings = user.gsm("settings pals");
    let mut settings = settings
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>());
    let players = settings.find(|row| row.first() == Some(&"servers.pals.settings.max_players"));
    assert_eq!(players.unwrap()[1..5], ["3", "1", "to", "255"]);

    assert!(user.gsm("start pals").contains("`gsm password pals`"));
    assert_eq!(user.play(), "3");
    assert!(user.gsm("list").contains("operating"));
    assert!(
        user.gsm("console pals build a house")
            .contains("Built: a house")
    );
    // The server gets the password that the user sees.
    let password = user.gsm("password pals");
    let length = format!("Password length: {}\n", password.trim().len());
    assert!(user.gsm("console pals password").contains(&length));
    assert!(
        user.gsm("log pals")
            .contains("World: new\nBuilt: a house\n")
    );
    for command in [
        "install pals",
        "update pals",
        "backup create pals",
        "remove pals --confirm pals",
    ] {
        assert!(user.refused(command).contains("Stop it first"), "{command}");
    }
    user.gsm("stop pals");
    assert!(user.gsm("log pals").ends_with("The world is saved.\n"));

    assert!(user.refused("remove pals").contains("`--confirm pals`"));
    assert!(
        user.refused("remove pals --confirm Pals")
            .contains("Type `pals`")
    );
    assert!(user.server("worlds").exists());
    user.gsm("remove pals --confirm pals");
    assert!(!user.server("").exists());
    assert!(user.gsm("list").contains("There are no servers"));
    assert!(user.gsm("daemon stop").contains("The daemon stopped"));
    user.repeat_until(|| user.daemon().is_none());
}

fn a_backup_saves_a_world() {
    let user = User::with_server();
    let world = user.server("worlds/world.wld");
    assert!(user.gsm("backup list pals").contains("no backups"));
    user.gsm("start pals");
    user.gsm("console pals build a castle");
    user.gsm("stop pals");
    user.install_game([1, 4, 7, 0]);
    assert!(user.gsm("update pals").contains("has the version 1.4.7"));
    // The update made the backup.
    assert!(user.gsm("backup list pals").contains("1.4.6.2"));
    assert!(
        user.gsm("update pals")
            .contains("already has the version 1.4.7")
    );

    fs::write(&world, "nothing").unwrap();
    assert!(
        user.refused("backup restore pals")
            .contains("`--confirm pals`")
    );
    assert_eq!(fs::read(&world).unwrap(), b"nothing");
    assert!(
        user.gsm("backup restore pals --confirm pals")
            .contains("before the restoration is in")
    );
    assert_eq!(fs::read(&world).unwrap(), b"a castle");
    user.gsm("start pals");
    assert!(user.gsm("log pals").ends_with("World: a castle\n"));
    user.gsm("stop pals");
    // The backups stay after the removal.
    assert!(
        user.gsm("remove pals --confirm pals")
            .contains("The backups stay in")
    );
}

fn a_failed_backup_stops_the_update() {
    let user = User::with_server();
    fs::create_dir_all(user.server("worlds")).unwrap();
    // A hacked server could try to put a file of the user into the backup.
    symlink("/etc/passwd", user.server("worlds/world.wld")).unwrap();
    user.install_game([1, 4, 7, 0]);
    let error = user.refused("update pals");
    assert!(error.contains("worlds/world.wld: it is a link"), "{error}");
    assert!(user.gsm("list").contains("stopped  1.4.6.2"));
    assert!(user.gsm("backup list pals").contains("no backups"));
}

fn a_changed_server_file_stops_the_start() {
    let user = User::with_server();
    let program = user.server("TerrariaServer.exe");
    let mut data = fs::read(&program).unwrap();
    data.push(0);
    fs::write(&program, data).unwrap();
    let error = user.refused("start pals");
    assert!(error.contains("`TerrariaServer.exe` changed"), "{error}");
    // The update to the same version corrects the file.
    user.gsm("update pals");
    user.gsm("start pals");
}

fn a_server_that_fails_starts_again() {
    let user = User::with_server();
    user.gsm("start pals");
    user.gsm("console pals fail");
    let list = user.gsm("list");
    assert!(list.contains("failed, starts again"), "{list}");
    assert!(list.contains("with the code 3"), "{list}");
    user.repeat_until(|| user.gsm("list").contains("operating"));
    assert_eq!(user.play(), "8");
    // The user can prevent the automatic start.
    user.gsm("console pals fail");
    user.gsm("stop pals");
    sleep(Duration::from_secs(11));
    assert!(user.gsm("list").contains("stopped"));
}

/// The launcher sees the end of the daemon, and it stops its server. The world stays correct.
fn a_server_survives_a_failed_daemon() {
    let user = User::with_server();
    user.gsm("start pals");
    let old = user.daemon();
    user.send_signal("-KILL");
    // The new daemon cannot start a second server with the same world.
    user.repeat_until(|| user.is_correct("start pals"));
    assert_ne!(user.daemon(), old);
    assert_eq!(user.play(), "8");
}

fn a_signal_stops_the_servers_and_the_daemon() {
    let user = User::with_server();
    user.gsm("start pals");
    user.send_signal("-TERM");
    user.repeat_until(|| user.daemon().is_none());
    assert!(user.gsm("log pals").ends_with("The world is saved.\n"));
    assert!(user.gsm("list").contains("stopped"));
}

fn an_incorrect_configuration_does_not_hide_a_server() {
    let user = User::with_server();
    user.gsm("start pals");
    let file = user.path(".config/gsm/servers.d/pals.d/60-local.conf");
    fs::write(&file, "memory_mib = 'much'").unwrap();
    let list = user.gsm("list");
    assert!(
        list.contains("60-local.conf:1: `servers.pals.memory_mib`"),
        "{list}"
    );
    assert!(list.contains("operating"), "{list}");
    user.gsm("stop pals");
    assert!(user.refused("start pals").contains("60-local.conf:1"));
    fs::remove_file(&file).unwrap();
    user.gsm("start pals");
}

fn shows_the_configuration_and_its_sources() {
    let user = User::new();
    let show = "config show --sources";
    assert!(user.gsm(show).contains("dns = \"quad9\"  # default\n"));
    let file = user.path(".config/gsm/updates.d/60-local.conf");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "# A comment\nchannel = 'rc'\n").unwrap();
    let line = format!("channel = \"rc\"  # {}:2\n", file.display());
    assert!(user.gsm(show).contains(&line));
    assert!(user.gsm("config show").contains("channel = \"rc\"\n"));

    // The software changes only its own file. The file of the user has a higher number, so it wins.
    let set = user.gsm("config set updates.channel stable");
    assert!(set.contains(&line), "{set}");
    fs::remove_file(&file).unwrap();
    user.gsm("config set updates.channel rc");
    assert!(user.gsm(show).contains("updates.d/50-gui.conf:3\n"));
    let reset = user.gsm("config reset updates.channel");
    assert_eq!(reset, "updates.channel = \"stable\"  # default\n");
    let error = user.refused("config set network.dns fast");
    assert!(error.contains("`network.dns`: "), "{error}");
    assert!(user.gsm(show).contains("dns = \"quad9\"  # default\n"));
}

/// The software must not accept the agreement for the user. This test does not accept it, and it downloads nothing.
fn the_user_must_accept_the_agreement() {
    let user = User::new();
    user.gsm("create survival minecraft-java");
    for command in [
        "install survival",
        "install survival --accept-agreement yes",
    ] {
        let error = user.refused(command);
        assert!(error.contains("agreement"), "{error}");
    }
    assert!(
        user.refused("start survival")
            .contains("You did not accept")
    );
    assert!(user.gsm("list").contains("not installed"));
}
