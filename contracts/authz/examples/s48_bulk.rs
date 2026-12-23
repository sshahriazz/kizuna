#![allow(clippy::all, clippy::pedantic, clippy::unwrap_used)]
// Throwaway measurement (S48): cost of a permission question by batch shape.
use std::sync::Arc;
use std::time::Instant;
use kizuna_contract_authz::spicedb::{*, relationship_update::Operation};
use kizuna_contract_authz::tuple::{self, Subject, Tuple};
use kizuna_contract_authz::*;
use tokio::sync::Semaphore;

const PEOPLE: usize = 50;
fn id(kind: u32, w: usize, n: usize) -> String { format!("{kind:08x}-0000-7000-8000-{w:06x}{n:06x}") }

async fn load(c: &Clients, first: usize, spaces: usize) {
    c.schema.clone().write_schema(WriteSchemaRequest { schema: SCHEMA.into() }).await.unwrap();
    for w in first..first + spaces {
        let ws = id(1, w, 0);
        let mut t: Vec<Tuple> = vec![tuple::owner(&ws, &id(2, w, 0))];
        for p in 0..PEOPLE { t.push(tuple::member(&ws, &id(2, w, p))); }
        let (m, mo, ad) = (id(3, w, 0), id(3, w, 1), id(3, w, 2));
        t.push(tuple::base_role(&m, &ws));
        for r in [&m, &mo] { for cap in [Capability::PinMessages, Capability::ManageInvites] { t.push(tuple::grant(&ws, cap, &Subject::Role(r.clone()))); } }
        for cap in [Capability::CreateChannels, Capability::MentionEveryone] { t.push(tuple::grant(&ws, cap, &Subject::Role(m.clone()))); }
        for cap in Capability::ALL { t.push(tuple::grant(&ws, cap, &Subject::Role(ad.clone()))); }
        for ch in 0..2 {
            let c = id(4, w, ch);
            t.push(tuple::channel_workspace(&c, &ws));
            for r in [Rule::Viewer, Rule::Poster] { t.push(tuple::access(&c, r, &Subject::Role(m.clone()))); }
            t.push(tuple::access(&c, Rule::Manager, &Subject::User(id(2, w, 0))));
        }
        let updates = t.iter().map(|t| RelationshipUpdate { operation: Operation::Touch as i32, relationship: Some(t.to_relationship()) }).collect();
        c.permissions.clone().write_relationships(WriteRelationshipsRequest { updates, ..Default::default() }).await.unwrap();
    }
}

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = Clients::new(tonic::transport::Endpoint::from_shared(a[1].clone()).unwrap().connect().await.unwrap(), Bearer::new("s48").unwrap());
    if a[2] == "load" { load(&c, a[3].parse().unwrap(), a[4].parse().unwrap()).await; return; }
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let (first, spaces, per, in_flight, view, shuffle) = (n(3), n(4), n(5), n(6), a[7] == "view", a[8] == "shuffle");
    // questions: (user, channel), a person's two together.
    let mut people: Vec<(usize, usize)> = (first..first + spaces).flat_map(|w| (0..PEOPLE).map(move |p| (w, p))).collect();
    if shuffle { fastrand::shuffle(&mut people); }
    let qs: Vec<(String, String)> = people.iter().flat_map(|&(w, p)| (0..2).map(move |ch| (id(2, w, p), id(4, w, ch)))).collect();
    let total = qs.len();
    let sem = Arc::new(Semaphore::new(in_flight));
    let start = Instant::now();
    let mut tasks = Vec::new();
    for chunk in qs.chunks(per) {
        let perms: Vec<&str> = if view { vec!["view"] } else { ChannelPermission::ALL.iter().map(|p| p.name()).collect() };
        let items = chunk.iter().flat_map(|(u, ch)| perms.iter().map(|p| CheckBulkPermissionsRequestItem {
            resource: Some(object("channel", ch)), permission: (*p).into(), subject: Some(subject("user", u, "")), context: None }).collect::<Vec<_>>()).collect();
        let (mut pc, place) = (c.permissions.clone(), sem.clone().acquire_owned().await.unwrap());
        tasks.push(tokio::spawn(async move {
            let t = Instant::now();
            let r = pc.check_bulk_permissions(CheckBulkPermissionsRequest { consistency: Some(Consistency { requirement: Some(consistency::Requirement::MinimizeLatency(true)) }), items, with_tracing: false }).await.unwrap().into_inner();
            drop(place);
            let yes = r.pairs.iter().filter(|p| matches!(&p.response, Some(check_bulk_permissions_pair::Response::Item(i)) if i.permissionship == 2)).count();
            (t.elapsed().as_secs_f64() * 1e3, yes)
        }));
    }
    let mut ms = Vec::new(); let mut yes = 0;
    for t in tasks { let (m, y) = t.await.unwrap(); ms.push(m); yes += y; }
    ms.sort_by(f64::total_cmp);
    let wall = start.elapsed().as_secs_f64();
    println!("per={per:3} flight={in_flight} view={view} shuffle={shuffle}: {total} questions, {} requests, wall {wall:.2}s = {:.0} q/s; request p50 {:.0} p95 {:.0} max {:.0} ms; yes {yes}", ms.len(), total as f64 / wall, ms[ms.len()/2], ms[ms.len()*95/100], ms[ms.len()-1]);
}
