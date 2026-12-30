use super::*;

struct Desk {
    seat: Seat,
    interval: u64,
    receive: u64,
    periodic: u64,
    check: u64,
    writes: u64,
    send: Option<u64>,
    open: Vec<String>,
    actions: Vec<u64>,
    done: usize,
}

fn budgets() -> (u64, u64) {
    let (code, body, _) = send("GET", &format!("{}/budgets", loopback()), vec![], &[]);
    assert_eq!(code, 200);
    let value = decode(&body, 256).unwrap();
    let number = |i: usize| u64::try_from(value.as_array().unwrap()[i].as_integer().unwrap()).unwrap();
    (number(0), number(1))
}

impl Desk {
    fn act(&mut self, now: u64) {
        let w = &self.seat.w;
        let visited = self.open[self.done % self.open.len()].clone();
        let ops = w.workspace.lock().unwrap().model.select_item_at("w", &visited, now * 1000).unwrap();
        w.store.write(ops);
        match self.done % 3 {
            0 => self.open.push(self.seat.tab(&format!("https://{}.test/{}", self.seat.name, self.done))),
            1 => {
                let id = self.open[1].clone();
                let parent = w.store.replica_local().unwrap().items[&id].membership.parent.clone().unwrap();
                w.move_item("w".into(), id, parent, 0, false).unwrap();
            }
            _ => { w.archive_item("w".into(), self.open.remove(0)).unwrap(); }
        }
        self.done += 1;
    }

    fn tick(&mut self, now: u64) -> bool {
        let edited = self.actions.get(self.done).is_some_and(|at| *at <= now);
        if edited { self.act(now); }
        let receive = now >= self.receive;
        let due = |send: Option<u64>, writes| send.is_some_and(|at| now >= at && now >= writes);
        if !edited && !receive && now < self.check && !due(self.send, self.writes) { return false; }
        if now >= self.check { self.check = now + 15; }
        let (w, m, k) = (&self.seat.w, &self.seat.m, &self.seat.k);
        if (edited || !receive && self.send.is_none()) && w.replica_pending().unwrap().edits > 0 {
            self.send = w.schedule_replica(k.clone(), m.clone(), false).unwrap().map(|wait| now + wait);
        }
        if !receive && !due(self.send, self.writes) { return false; }
        let periodic = now >= self.periodic;
        let cycle = w.run_replica_sync(k.clone(), m.clone(), periodic, false).unwrap();
        if periodic { self.periodic = now + 300; }
        self.receive = now + self.interval;
        match cycle.progress {
            SyncReplicaProgress::Current => (self.send, self.writes) = (None, now),
            SyncReplicaProgress::Wait { retry_at_seconds, relay_now_seconds } => {
                self.writes = now + retry_at_seconds.saturating_sub(relay_now_seconds);
                self.send = Some(self.writes);
            }
            _ => panic!("unexpected progress"),
        }
        true
    }
}

#[test]
#[ignore]
fn load() {
    let setting = std::env::var("PAGE_LOAD").expect("PAGE_LOAD=<macs>,<front macs>,<editing macs>,<edits per hour>,<hours>,<front receive seconds>");
    let [macs, front, editing, rate, hours, seconds] = setting.split(',').map(|n| n.parse::<u64>().unwrap())
        .collect::<Vec<_>>().try_into().unwrap();
    let real = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    NOW.store(real, SeqCst);
    let (a, mac, dir, group) = creator();
    let mut seats = vec![Seat::new("a", a, mac, group.credential_bytes().unwrap())];
    for name in ["b", "c", "d", "e"].into_iter().take(macs as usize - 1) {
        let seat = join(&seats[0], &dir, name);
        seats.push(seat);
        for seat in &mut seats { assert!(seat.sync(), "{:?}", seat.errors); }
    }
    let start = (NOW.load(SeqCst) / 86_400_000 + 1) * 86400;
    NOW.store(start * 1000, SeqCst);
    let mut random = 7u64;
    let mut desks: Vec<_> = seats.into_iter().enumerate().map(|(i, mut seat)| {
        let open = (0..6).map(|n| seat.tab(&format!("https://{}.test/first/{n}", seat.name))).collect();
        assert!(seat.sync(), "{:?}", seat.errors);
        let actions = if i as u64 >= editing { vec![] } else {
            (0..rate * hours).map(|n| {
                random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                n * 3600 / rate + (random >> 33) % (3600 / rate)
            }).collect()
        };
        let interval = if (i as u64) < front { seconds } else { 300 };
        Desk { seat, interval, receive: 0, periodic: 0, check: 0, writes: 0, send: None, open, actions, done: 0 }
    }).collect();
    for _ in 0..2 { for desk in &mut desks { assert!(desk.seat.sync()); } }
    let start = NOW.load(SeqCst) / 1000 + 60;
    for (i, desk) in desks.iter_mut().enumerate() {
        desk.receive = start + i as u64 * desk.interval / macs;
        desk.periodic = start + i as u64 * 300 / macs;
        desk.check = desk.receive;
        for at in &mut desk.actions { *at += start; }
        desk.seat.m.log.lock().unwrap().clear();
    }
    let first = budgets();
    let mut last = first;
    let (mut runs, mut sending, mut receiving) = (0, 0, 0);
    for now in start..start + hours * 3600 {
        NOW.store(now * 1000, SeqCst);
        for desk in &mut desks {
            let commits = |desk: &Desk| desk.seat.m.log.lock().unwrap().iter()
                .filter(|r| r.2.ends_with("/commit") && r.3 == 200).count();
            let before = commits(desk);
            if !desk.tick(now) { continue; }
            runs += 1;
            let next = budgets();
            if commits(desk) > before { sending += next.0 - last.0; } else { receiving += next.0 - last.0; }
            last = next;
        }
        if (now - start) % 3600 == 3599 {
            eprintln!("hour={} pages={} rows={}", (now - start) / 3600 + 1, last.0 - first.0, budgets().1 - first.1);
        }
    }
    let mut paths = std::collections::BTreeMap::new();
    for desk in &desks {
        for (_, _, url, status) in desk.seat.m.log.lock().unwrap().iter() {
            *paths.entry((url.rsplit('/').next().unwrap().to_owned(), *status)).or_insert(0) += 1;
        }
    }
    let edits: usize = desks.iter().map(|d| d.done).sum();
    let end = budgets();
    eprintln!("macs={macs} front={front} editing={editing} rate={rate} hours={hours} seconds={seconds} edits={edits} runs={runs} pages={} sending={sending} receiving={receiving} rows={} {paths:?}",
        end.0 - first.0, end.1 - first.1);
    NOW.store((NOW.load(SeqCst) / 86_400_000 + 1) * 86_400_000, SeqCst);
    for _ in 0..3 { for desk in &mut desks { assert!(desk.seat.sync(), "{:?}", desk.seat.errors); } }
    for desk in &desks { split_test::same_contents(&desks[0].seat.w, &desk.seat.w); }
}
