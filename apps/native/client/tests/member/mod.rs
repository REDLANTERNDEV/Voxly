//! A signed-in member at a mock server, and what they know of it.
#![allow(dead_code)]

use std::{path::Path, time::Duration};

use tokio::sync::mpsc;
use voxly_client::{
    Client, ClientCommand, ClientEvent, places::Places, session::Session, workspace::Workspace,
};
use voxly_media::devices::Devices;

use crate::support::{Folder, Server};

pub struct Member {
    pub workspace: Workspace,
    pub commands: mpsc::UnboundedSender<ClientCommand>,
    pub events: mpsc::UnboundedReceiver<ClientEvent>,
    pub problems: Vec<String>,
}

impl Member {
    pub async fn start(server: &Server, folder: &Folder) -> Self {
        let session = server.sign_in(folder.keep()).await;
        let mut member = Self::with(&session, places(server, &folder.file("places.json"))).await;
        member.listed().await;
        member
    }

    pub async fn with(session: &Session, places: Places) -> Self {
        let user = session.me().await.unwrap();
        let (commands, events) = Client::start(session.clone(), user.clone(), Devices::Synthetic);
        Self {
            workspace: Workspace::new(places, user.clone()),
            commands,
            events,
            problems: Vec::new(),
        }
    }

    pub async fn next(&mut self) -> ClientEvent {
        let event = tokio::time::timeout(Duration::from_secs(10), self.events.recv());
        let event = event.await.expect("nothing happened").expect("it ended");
        if let ClientEvent::Problem(text) = &event {
            self.problems.push(text.clone());
        }
        self.workspace.hear(&event);
        event
    }

    /// Until everything has arrived that is asked for after a connect.
    pub async fn listed(&mut self) {
        while !matches!(self.next().await, ClientEvent::Listed) {}
    }

    pub async fn until(&mut self, what: &str, wanted: impl Fn(&Workspace) -> bool) {
        let seen = async {
            while !wanted(&self.workspace) {
                self.next().await;
            }
        };
        let seen = tokio::time::timeout(Duration::from_secs(10), seen).await;
        seen.unwrap_or_else(|_| panic!("never: {what}"));
    }

    /// Long enough for an answer that must change nothing to have done its harm.
    pub async fn a_moment(&mut self) {
        let _ = tokio::time::timeout(Duration::from_millis(300), async {
            loop {
                self.next().await;
            }
        })
        .await;
    }

    pub fn open_server(&mut self, server: &str) {
        if let Some(command) = self.workspace.open_server(server) {
            let _ = self.commands.send(command);
        }
    }

    pub fn names(&self) -> Vec<&str> {
        let channels = self.workspace.channels().expect("no channels yet");
        channels.rooms.iter().map(|room| &*room.name).collect()
    }

    pub fn at(&self) -> (&str, Option<&str>) {
        let server = self.workspace.server().map_or("", |server| &server.name);
        (server, self.workspace.room().map(|room| &*room.name))
    }
}

pub fn places(server: &Server, file: &Path) -> Places {
    Places::read(Some(file.to_owned()), &server.at(), "u")
}
