//! Checks this crate against `packages/shared/examples`, which TypeScript checks
//! against `packages/shared/src/index.ts`.
//!
//! What a type here allows comes from its schema, which `schemars` derives from the
//! same attributes serde uses. So nothing has to be listed: a field, a word or a union
//! member that no example shows is found, as is one that an example has and Rust lacks.

use std::collections::{BTreeMap, BTreeSet};

use schemars::{JsonSchema, SchemaGenerator};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    events::{each_client_event, each_server_event},
    mention::{MessageMention, MessageMentionInput, rewrite_mention_labels, valid_mention_ranges},
    requests::each_route,
    signal::{VoiceSignalingState, should_ignore_incoming_offer, should_initiate_peer_connection},
};

fn shared(path: &str) -> String {
    let path = format!(
        "{}/../../../packages/shared/{path}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

pub(crate) fn examples(name: &str) -> Value {
    serde_json::from_str(&shared(&format!("examples/{name}.json"))).unwrap()
}

/// What one Rust type allows, and whether it takes an example.
pub(crate) struct Shape {
    schema: Value,
    takes: fn(&Value) -> Result<(), String>,
}

impl Shape {
    pub fn read<T: DeserializeOwned + JsonSchema>() -> Self {
        Self {
            schema: SchemaGenerator::default()
                .into_root_schema_for::<T>()
                .to_value(),
            takes: |example| {
                serde_json::from_value::<T>(example.clone())
                    .map(drop)
                    .map_err(|error| error.to_string())
            },
        }
    }

    /// What this app sends has to come out as the example says, too.
    pub fn written<T: Serialize + DeserializeOwned + JsonSchema>() -> Self {
        Self {
            takes: |example| {
                let sent: T =
                    serde_json::from_value(example.clone()).map_err(|error| error.to_string())?;
                let sent = serde_json::to_value(sent).map_err(|error| error.to_string())?;
                (sent == *example)
                    .then_some(())
                    .ok_or_else(|| format!("is sent as {sent}"))
            },
            ..Self::read::<T>()
        }
    }

    fn carries_nothing(&self) -> bool {
        self.schema["type"] == "null"
    }
}

/// Goes through examples and notes what they show of the types they are for.
#[derive(Default)]
struct Reading {
    definitions: Map<String, Value>,
    /// Everything the types allow, and whether an example showed it.
    allowed: BTreeMap<String, bool>,
    names: BTreeSet<String>,
    problems: Vec<String>,
}

impl Reading {
    fn go(&mut self, label: &str, shape: &Shape, examples: &[Value]) {
        if shape.carries_nothing() {
            if !examples.is_empty() {
                self.problems
                    .push(format!("{label} carries nothing here, and has an example"));
            }
            return;
        }
        if examples.is_empty() {
            self.problems.push(format!("{label} has no example"));
        }
        self.definitions = shape.schema["$defs"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let name = shape.schema["title"].as_str().unwrap_or(label);
        self.names.insert(name.into());
        // A type of its own is named after itself, wherever it is met.
        let at = if shape.schema["type"] == "object" || shape.schema.get("oneOf").is_some() {
            name
        } else {
            label
        };
        for (index, example) in examples.iter().enumerate() {
            let before = self.problems.len();
            self.check(&shape.schema, example, at);
            for problem in &mut self.problems[before..] {
                *problem = format!("{label}, example {}: {problem}", index + 1);
            }
            if let Err(error) = (shape.takes)(example) {
                self.problems
                    .push(format!("{label}, example {}: {error}", index + 1));
            }
        }
    }

    fn definition(&self, schema: &Value) -> Option<(String, Value)> {
        let name = schema["$ref"].as_str()?.strip_prefix("#/$defs/")?;
        Some((name.into(), self.definitions[name].clone()))
    }

    fn allow(&mut self, what: String, shown: bool) {
        *self.allowed.entry(what).or_default() |= shown;
    }

    fn check(&mut self, schema: &Value, value: &Value, at: &str) {
        if value.is_null() {
            if !self.fits(schema, value) {
                self.problems.push(format!("{at} is null"));
            }
            return;
        }
        let known = self.walk(schema, value, at);
        for key in value.as_object().into_iter().flat_map(Map::keys) {
            if !known.contains(key) {
                self.problems
                    .push(format!("{at}.{key} is not known in Rust"));
            }
        }
    }

    /// The fields that `schema` knows of an object.
    fn walk(&mut self, schema: &Value, value: &Value, at: &str) -> BTreeSet<String> {
        let mut known = BTreeSet::new();
        if let Some((name, definition)) = self.definition(schema) {
            self.names.insert(name.clone());
            // Words count where they are used, because another union may have fewer.
            let words = definition.get("enum").is_some();
            known.extend(self.walk(&definition, value, if words { at } else { &name }));
        }
        for part in list(schema, "allOf") {
            known.extend(self.walk(part, value, at));
        }
        for union in ["oneOf", "anyOf"] {
            let members: Vec<_> = list(schema, union)
                .iter()
                .filter(|member| member["type"] != "null")
                .collect();
            let mut taken = false;
            for member in &members {
                let fits = self.fits(member, value);
                if members.len() > 1 {
                    self.allow(format!("{at} is never {}", self.describe(member)), fits);
                }
                if fits && !taken {
                    taken = true;
                    known.extend(self.walk(member, value, at));
                }
            }
            if !members.is_empty() && !taken {
                self.problems
                    .push(format!("{at} is not known in Rust: {value}"));
            }
        }
        for (name, field) in schema["properties"].as_object().into_iter().flatten() {
            known.insert(name.clone());
            let inner = format!("{at}.{name}");
            let must = list(schema, "required")
                .iter()
                .any(|one| one == name.as_str());
            if !must || self.may_be_null(field) {
                let without = value.get(name).is_none_or(Value::is_null);
                self.allow(
                    format!("{inner} may be missing in Rust, and never is"),
                    without,
                );
            }
            self.allow(
                format!("{inner} is in no example"),
                value.get(name).is_some(),
            );
            if let Some(value) = value.get(name) {
                self.check(field, value, &inner);
            }
        }
        for word in list(schema, "enum") {
            self.allow(format!("{at} is never {word}"), word == value);
        }
        if let (Some(items), Some(values)) = (schema.get("items"), value.as_array()) {
            self.allow(format!("{at} is always empty"), !values.is_empty());
            for value in values {
                self.check(items, value, &format!("{at}[]"));
            }
        }
        if !self.fits_itself(schema, value) {
            self.problems
                .push(format!("{at} is not known in Rust: {value}"));
        }
        known
    }

    fn may_be_null(&self, field: &Value) -> bool {
        self.fits(field, &Value::Null)
    }

    /// Whether `value` could be this member of a union.
    fn fits(&self, schema: &Value, value: &Value) -> bool {
        let any = |union: &str| {
            let members = list(schema, union);
            members.is_empty() || members.iter().any(|member| self.fits(member, value))
        };
        self.fits_itself(schema, value)
            && self
                .definition(schema)
                .is_none_or(|(_, definition)| self.fits(&definition, value))
            && list(schema, "allOf")
                .iter()
                .all(|part| self.fits(part, value))
            && any("oneOf")
            && any("anyOf")
            && list(schema, "required")
                .iter()
                .all(|name| value.get(name.as_str().unwrap()).is_some())
            && schema["properties"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, field)| field.get("const").is_some())
                .all(|(name, field)| value.get(name) == field.get("const"))
    }

    /// Its own type and words, without what it refers to.
    fn fits_itself(&self, schema: &Value, value: &Value) -> bool {
        let is = |name: &Value| match name.as_str().unwrap() {
            "null" => value.is_null(),
            "boolean" => value.is_boolean(),
            "string" => value.is_string(),
            "integer" | "number" => value.is_number(),
            "array" => value.is_array(),
            "object" => value.is_object(),
            other => panic!("this check does not know the schema type {other}"),
        };
        let typed = match &schema["type"] {
            Value::Null => true,
            Value::Array(names) => names.iter().any(is),
            name => is(name),
        };
        let words = list(schema, "enum");
        typed
            && (words.is_empty() || words.contains(value))
            && schema.get("const").is_none_or(|only| only == value)
    }

    /// A member of a union in as few words as tell it apart.
    fn describe(&self, member: &Value) -> String {
        if let Some((name, _)) = self.definition(member) {
            return name;
        }
        let tags: Vec<_> = member["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, field)| Some(format!("{name}: {}", field.get("const")?)))
            .collect();
        if tags.is_empty() {
            member["type"].to_string()
        } else {
            format!("{{ {} }}", tags.join("; "))
        }
    }

    fn finish(self) -> Vec<String> {
        let unseen = self
            .allowed
            .into_iter()
            .filter(|(_, shown)| !shown)
            .map(|(what, _)| what);
        self.problems.into_iter().chain(unseen).collect()
    }
}

fn list<'a>(schema: &'a Value, key: &str) -> &'a [Value] {
    schema[key]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// The names an example list has that nothing in Rust asked for.
struct Names<'a>(&'a Value, BTreeSet<&'static str>);

impl Names<'_> {
    fn take(&mut self, reading: &mut Reading, what: &str, name: &'static str) -> &Value {
        self.1.insert(name);
        let example = &self.0[name];
        if example.is_null() {
            reading.problems.push(format!(
                "{what} \"{name}\" is in Rust, and packages/shared has no example of it"
            ));
        }
        example
    }

    fn finish(self, reading: &mut Reading, what: &str) {
        for name in self.0.as_object().unwrap().keys() {
            if !self.1.contains(name.as_str()) {
                reading.problems.push(format!(
                    "{what} \"{name}\" is in packages/shared and not in Rust"
                ));
            }
        }
    }
}

/// Everything about which this crate and the examples disagree, in words that name it.
fn drift(events: &Value, requests: &Value, rules: &Value) -> Vec<String> {
    let mut reading = Reading::default();

    let mut names = Names(&events["serverToClient"], BTreeSet::new());
    each_server_event(|name, payload| {
        let example = names.take(&mut reading, "event", name).clone();
        if let Some(sent) = example.as_array() {
            reading.go(name, &payload, sent);
        }
    });
    names.finish(&mut reading, "event");

    let mut names = Names(&events["clientToServer"], BTreeSet::new());
    each_client_event(|name, sent, answer| {
        let example = names.take(&mut reading, "event", name).clone();
        if example.is_object() {
            reading.go(name, &sent, list(&example, "sent"));
            if answer.is_some() != example.get("answered").is_some() {
                let which = if answer.is_some() {
                    "only Rust"
                } else {
                    "only packages/shared"
                };
                reading
                    .problems
                    .push(format!("event \"{name}\" is acknowledged in {which}"));
            } else if let Some(answer) = answer {
                reading.go(
                    &format!("{name} answer"),
                    &answer,
                    list(&example, "answered"),
                );
            }
        }
    });
    names.finish(&mut reading, "event");

    let mut names = Names(requests, BTreeSet::new());
    each_route(|name, body, answer| {
        let example = names.take(&mut reading, "route", name).clone();
        if example.is_object() {
            reading.go(&format!("{name} body"), &body, list(&example, "body"));
            reading.go(&format!("{name} answer"), &answer, list(&example, "answer"));
        }
    });
    names.finish(&mut reading, "route");

    let mut rule = |name: &str, argument: usize, shape: Shape| {
        let given: Vec<_> = list(rules, name)
            .iter()
            // A refused case may hold what no type here can.
            .filter(|case| name != "validMentionRanges" || case["answer"] == true)
            .map(|case| case["given"][argument].clone())
            .collect();
        reading.go(&format!("{name} argument {}", argument + 1), &shape, &given);
    };
    rule(
        "shouldIgnoreIncomingOffer",
        2,
        Shape::read::<VoiceSignalingState>(),
    );
    rule(
        "validMentionRanges",
        1,
        Shape::read::<Vec<MessageMentionInput>>(),
    );
    rule(
        "rewriteMentionLabels",
        1,
        Shape::read::<Vec<MessageMention>>(),
    );

    // A type that none of the above reaches is one no example is asked about.
    for (file, name) in declared() {
        let reached = |known: &String| {
            known == &name
                || known
                    .strip_prefix(&name)
                    .is_some_and(|rest| rest.starts_with('_'))
        };
        if !reading.names.iter().any(reached) {
            reading.problems.push(format!(
                "{name} in {file} belongs to no event, route or rule"
            ));
        }
    }
    reading.finish()
}

/// Every type the wire modules declare, by reading them.
fn declared() -> Vec<(String, String)> {
    /// Not of the wire: this crate's own words for an answer, a version and a failure.
    const OWN: [&str; 3] = ["lib.rs", "version.rs", "examples.rs"];
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        if OWN.contains(&file.as_str()) {
            continue;
        }
        for line in std::fs::read_to_string(&path).unwrap().lines() {
            let line = line.trim_start();
            let rest = line
                .strip_prefix("pub struct ")
                .or_else(|| line.strip_prefix("pub enum "));
            let name: String = rest
                .unwrap_or_default()
                .chars()
                .take_while(|letter| letter.is_alphanumeric())
                .collect();
            // Not a type of the wire, or, for the target, a part of both kinds of Mention
            // that their schemas hold without its name.
            let apart = ["ServerEvent", "Unreadable", "MentionTarget"].contains(&name.as_str());
            // A macro's own `$Name` leaves nothing.
            if !name.is_empty() && !apart {
                found.push((file.clone(), name));
            }
        }
    }
    assert!(found.len() > 40, "the declarations were not found");
    found
}

#[test]
fn every_event_field_and_union_member_is_the_same_in_both_languages() {
    let problems = drift(
        &examples("events"),
        &examples("requests"),
        &examples("rules"),
    );
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// Every field of a Mention, which has no `Debug` of its own. A new field does not compile
/// until it is here.
fn shown(mention: &MessageMention) -> String {
    let MessageMention {
        target,
        id,
        start,
        end,
        nickname,
        mention_code,
        author_deleted,
        recipient_ids,
        role_name,
        role_color,
        role_kind,
        role_deleted,
    } = mention;
    let place = (target, id, start, end);
    let person = (nickname, mention_code, author_deleted, recipient_ids);
    let role = (role_name, role_color, role_kind, role_deleted);
    format!("{place:?} {person:?} {role:?}")
}

/// What one rule answers here and in the shared table, or `None` for a rule that is not
/// here. As text, because each rule answers with a type of its own.
fn answers(rule: &str, case: &Value) -> Option<[String; 2]> {
    let (given, expected) = (&case["given"], &case["answer"]);
    let text = |index: usize| given[index].as_str().unwrap();
    let mentions =
        |value: &Value| serde_json::from_value::<Vec<MessageMention>>(value.clone()).unwrap();
    let answer = match rule {
        "shouldInitiatePeerConnection" => should_initiate_peer_connection(text(0), text(1)),
        "shouldIgnoreIncomingOffer" => should_ignore_incoming_offer(
            text(0),
            text(1),
            serde_json::from_value(given[2].clone()).unwrap(),
            given[3].as_bool().unwrap(),
        ),
        // A range that is no whole number from zero up does not even become a Mention here.
        "validMentionRanges" => {
            serde_json::from_value::<Vec<MessageMentionInput>>(given[1].clone())
                .is_ok_and(|mentions| valid_mention_ranges(text(0), &mentions))
        }
        "rewriteMentionLabels" => {
            let expected = (
                expected["body"].as_str().unwrap().to_owned(),
                mentions(&expected["mentions"]),
            );
            let answer = rewrite_mention_labels(text(0), &mentions(&given[1]));
            return Some([answer, expected].map(|(body, mentions)| {
                let mentions: Vec<_> = mentions.iter().map(shown).collect();
                format!("{body:?} {mentions:?}")
            }));
        }
        _ => return None,
    };
    Some([answer.to_string(), expected.to_string()])
}

#[test]
fn the_shared_rules_answer_as_they_do_in_typescript() {
    for (rule, cases) in examples("rules").as_object().unwrap() {
        for case in cases.as_array().unwrap() {
            let [here, there] = answers(rule, case)
                .unwrap_or_else(|| panic!("the rule {rule} is in packages/shared and not in Rust"));
            assert_eq!(here, there, "{rule} of {}", case["given"]);
        }
    }
}

/// What the check says once `change` is made to the examples, which is what a change in
/// `packages/shared` alone comes down to: its own test asks for examples that fit it.
fn after(change: impl Fn(&mut Value, &mut Value)) -> Vec<String> {
    let (mut events, mut requests) = (examples("events"), examples("requests"));
    change(&mut events, &mut requests);
    drift(&events, &requests, &examples("rules"))
}

fn names(problems: &[String], what: &str) {
    assert!(
        problems.iter().any(|problem| problem.contains(what)),
        "nothing says {what:?} in {problems:#?}"
    );
}

/// Goes to every object that has `field`.
fn each_with(value: &mut Value, field: &str, change: &impl Fn(&mut Map<String, Value>)) {
    match value {
        Value::Array(values) => values
            .iter_mut()
            .for_each(|value| each_with(value, field, change)),
        Value::Object(fields) => {
            fields
                .values_mut()
                .for_each(|value| each_with(value, field, change));
            if fields.contains_key(field) {
                change(fields);
            }
        }
        _ => {}
    }
}

#[test]
fn a_field_that_only_typescript_changed_is_named() {
    let gone = after(|events, _| {
        each_with(events, "viewerInVoiceRoom", &|snapshot| {
            snapshot.remove("viewerInVoiceRoom");
        })
    });
    names(&gone, "viewerInVoiceRoom");
    // Nothing fails to read without this one, because Rust may do without it.
    let optional = after(|events, _| {
        each_with(events, "deletedRoomId", &|change| {
            change.remove("deletedRoomId");
        })
    });
    names(
        &optional,
        "ServerRoomsChanged.deletedRoomId is in no example",
    );
    let new = after(|_, requests| {
        each_with(requests, "expiresAt", &|config| {
            config.insert("relayRegion".into(), "eu".into());
        })
    });
    names(&new, "RtcConfigResponse.relayRegion is not known in Rust");
    let other_type = after(|_, requests| {
        each_with(requests, "expiresAt", &|config| {
            config.insert("expiresAt".into(), "2027-01-01T00:00:00Z".into());
        })
    });
    names(&other_type, "RtcConfigResponse.expiresAt");
}

#[test]
fn an_event_or_route_that_only_typescript_changed_is_named() {
    let renamed = after(|events, requests| {
        let sent = events["serverToClient"].as_object_mut().unwrap();
        let example = sent.remove("voice:moveTo").unwrap();
        sent.insert("voice:sendTo".into(), example);
        let answered = events["clientToServer"].as_object_mut().unwrap();
        let example = answered.remove("room:join").unwrap();
        answered.insert("room:enter".into(), example);
        let routes = requests.as_object_mut().unwrap();
        let example = routes.remove("GET /api/me").unwrap();
        routes.insert("GET /api/self".into(), example);
    });
    let acknowledged = after(|events, _| {
        let sent = &mut events["clientToServer"];
        sent["voice:leave"]["answered"] = serde_json::json!([]);
        sent["connection:probe"] = serde_json::json!({});
    });
    names(
        &acknowledged,
        "event \"voice:leave\" is acknowledged in only packages/shared",
    );
    names(
        &acknowledged,
        "event \"connection:probe\" is acknowledged in only Rust",
    );
    for (old, new) in [
        ("event \"voice:moveTo\"", "event \"voice:sendTo\""),
        ("event \"room:join\"", "event \"room:enter\""),
        ("route \"GET /api/me\"", "route \"GET /api/self\""),
    ] {
        names(
            &renamed,
            &format!("{old} is in Rust, and packages/shared has no"),
        );
        names(
            &renamed,
            &format!("{new} is in packages/shared and not in Rust"),
        );
    }
}

#[test]
fn a_union_member_that_only_typescript_changed_is_named() {
    let new = after(|events, _| {
        events["serverToClient"]["voice:forceLeave"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({ "roomId": "r", "reason": "room-closed" }));
        events["serverToClient"]["rtc:signal"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "roomId": "r", "fromUserId": "u", "signal": { "type": "hold" }
            }));
    });
    names(&new, "room-closed");
    names(&new, "hold");
    let gone = after(|events, _| {
        let left = events["serverToClient"]["voice:forceLeave"]
            .as_array_mut()
            .unwrap();
        left.retain(|example| example["reason"] != "room_deleted");
        for way in ["serverToClient", "clientToServer"] {
            let signals = &mut events[way]["rtc:signal"];
            let signals = if way == "clientToServer" {
                &mut signals["sent"]
            } else {
                signals
            };
            signals
                .as_array_mut()
                .unwrap()
                .retain(|example| example["signal"]["type"] != "recovery-request");
        }
    });
    names(&gone, "VoiceForceLeave.reason is never \"room_deleted\"");
    names(&gone, "recovery-request");
}

#[test]
fn a_change_in_rust_alone_is_named() {
    use crate::voice::VoiceForceLeaveReason;

    words! {
        pub enum LongerReason { Kicked = "kicked", Closed = "room-closed" }
    }

    /// `VoiceForceLeave` with a field gone, one renamed, one more, or another word.
    #[derive(serde::Deserialize, JsonSchema)]
    #[serde(rename_all = "camelCase")]
    #[expect(dead_code)]
    struct Shorter {
        room_id: String,
    }
    #[derive(serde::Deserialize, JsonSchema)]
    #[serde(rename_all = "camelCase")]
    #[expect(dead_code)]
    struct Renamed {
        channel_id: String,
        reason: VoiceForceLeaveReason,
    }
    #[derive(serde::Deserialize, JsonSchema)]
    #[serde(rename_all = "camelCase")]
    #[expect(dead_code)]
    struct Longer {
        room_id: Option<String>,
        reason: LongerReason,
        since: Option<String>,
    }

    let events = examples("events");
    let read = |shape: Shape| {
        let mut reading = Reading::default();
        let sent = list(&events["serverToClient"], "voice:forceLeave");
        reading.go("voice:forceLeave", &shape, sent);
        reading.finish()
    };
    names(
        &read(Shape::read::<Shorter>()),
        "Shorter.reason is not known in Rust",
    );
    names(
        &read(Shape::read::<Renamed>()),
        "Renamed.roomId is not known in Rust",
    );
    names(&read(Shape::read::<Renamed>()), "missing field `channelId`");
    let longer = read(Shape::read::<Longer>());
    names(&longer, "Longer.since is in no example");
    names(
        &longer,
        "Longer.roomId may be missing in Rust, and never is",
    );
    names(&longer, "Longer.reason is never \"room-closed\"");
}

#[test]
fn the_newest_contract_this_app_speaks_is_the_one_in_packages_shared() {
    let stated = &examples("requests")["GET /api/config"]["answer"][0]["contractVersion"];
    assert_eq!(stated, *crate::version::SPOKEN.end());
}
