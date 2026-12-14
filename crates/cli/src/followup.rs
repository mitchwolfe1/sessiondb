//! Source evidence for the exchange selected by search. No sentiment or score is inferred.
use serde::Serialize;
use sessiondb_client::Client;
use sessiondb_types::{
    AroundOptions, ContentBlock, FullContentBlock, Message, MessageContext, Origin, Role,
    SearchMatch,
};
use uuid::Uuid;

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum Followup {
    LaterUserReply {
        message_id: Uuid,
        url: String,
        excerpt: String,
        truncated: bool,
    },
    Unknown,
    Unavailable,
}

fn text_blocks(message: &Message) -> impl Iterator<Item = &str> {
    message.content.iter().filter_map(|b| match b {
        ContentBlock::Full(FullContentBlock::Text { text }) => Some(text.as_str()),
        _ => None,
    })
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’' && c != '_')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase().replace('’', "'"))
        .collect()
}

fn visible_text(text: &str) -> &str {
    let text = text.trim();
    // Some native transcripts wrap the recorded user's visible text.
    if let Some(body) = text
        .strip_prefix("<USER_REQUEST>")
        .and_then(|s| s.split_once("</USER_REQUEST>"))
        .map(|(body, _)| body.trim())
        .filter(|body| !body.is_empty())
    {
        return body;
    }
    text.strip_prefix("<message ")
        .and_then(|s| s.split_once('>'))
        .and_then(|(_, s)| s.strip_suffix("</message>"))
        .unwrap_or(text)
        .trim()
}

// Adjacency establishes the branch, not the topic. Quote only a short direct
// reaction or feedback about a named part of the preceding work. Keep unclear
// continuations available through ordinary history reads.
fn relates(reply: &str, work: &str) -> bool {
    let tokens = words(reply);
    let phrase = tokens.join(" ");
    if tokens.is_empty()
        || reply.ends_with('?')
        || [
            "new task",
            "new topic",
            "another question",
            "different subject",
            "different task",
            "different project",
            "unrelated",
            "something else",
            "move on to",
            "separately",
            "by the way",
        ]
        .iter()
        .any(|switch| phrase.contains(switch))
    {
        return false;
    }
    // These cues select a quotation; they never assign success or failure.
    const FEEDBACK: &str = "accept accepted approved correct exactly failed failing fails fixed good great incorrect missing passed passes rejected right working works worked wrong broken expected needed wanted redo retry again";
    const REACTION: &str = "yes no okay ok thank thanks you please that that's thats this it it's its is was isn't doesn't didn't not still now looks look much better try go i what";
    const COMMON: &str = "with from have your about would should there here after before also they them when then some other could will need want work change please something reported another";
    const REVISIONS: &str = "add change fix include keep remove replace revise update use";
    let contains = |list: &str, word: &str| list.split_ascii_whitespace().any(|s| s == word);
    let feedback = tokens.iter().any(|s| contains(FEEDBACK, s));
    if feedback
        && tokens.len() <= 14
        && tokens
            .iter()
            .all(|s| contains(FEEDBACK, s) || contains(REACTION, s))
    {
        return !work.trim_end().ends_with('?');
    }
    let revision = tokens.iter().take(4).any(|s| contains(REVISIONS, s));
    if !(feedback || revision) {
        return false;
    }
    let subject = words(work);
    let mut shared = std::collections::HashSet::new();
    for s in &tokens {
        if s.chars().count() >= 4
            && !contains(COMMON, s)
            && !contains(REACTION, s)
            && !contains(FEEDBACK, s)
            && !contains(REVISIONS, s)
            && subject.contains(s)
        {
            if s.chars().count() >= 6 {
                return true;
            }
            shared.insert(s);
        }
    }
    shared.len() >= 2
}

fn from_messages(hit: &SearchMatch, end: &Message, reply: &Message) -> Followup {
    if end.id != hit.leaf_id
        || end.session_id != hit.session_id
        || end.role != Role::Assistant
        || end.origin != Origin::Model
        || reply.session_id != hit.session_id
        || reply.conversation_parent_id != Some(end.id)
        || reply.role != Role::User
        || reply.origin != Origin::NativeUser
    {
        return Followup::Unknown;
    }
    let work = text_blocks(end).collect::<Vec<_>>().join("\n");
    if work.trim().is_empty() {
        return Followup::Unknown;
    }
    let text = text_blocks(reply)
        .map(visible_text)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let excerpt: String = text.chars().take(400).collect();
    // Readers must be able to see the evidence used to tie the reply to the work.
    if !relates(&excerpt, &work) {
        return Followup::Unknown;
    }
    let Some((base, _)) = hit.url.rsplit_once('/') else {
        return Followup::Unknown;
    };
    Followup::LaterUserReply {
        message_id: reply.id,
        url: format!("{base}/{}", reply.id),
        truncated: reply.truncated || excerpt.len() < text.len(),
        excerpt,
    }
}

pub(crate) async fn for_hit(
    client: &Client,
    hit: &SearchMatch,
    context: &MessageContext,
) -> Followup {
    // A search leaf is the end of the matched exchange. Ask for its immediate
    // child rather than scanning a long session or jumping to its final turn.
    if let Some(i) = context.data.iter().position(|m| m.id == hit.leaf_id) {
        let end = &context.data[i];
        if let Some(next) = context.data.get(i + 1) {
            return from_messages(hit, end, next);
        }
        if end.role != Role::Assistant || !context.branch_choices.is_empty() {
            return Followup::Unknown;
        }
    }
    match client
        .read_around(
            hit.leaf_id,
            &AroundOptions {
                before: Some(0),
                after: Some(1),
                leaf_id: None,
            },
        )
        .await
    {
        Ok(branch) => match branch.data.as_slice() {
            [end, reply] => from_messages(hit, end, reply),
            _ => Followup::Unknown,
        },
        Err(sessiondb_client::Error::Problem(p)) if p.status == 404 => Followup::Unknown,
        Err(_) => Followup::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn distinguishes_replies_from_new_work() {
        let work = "I exported the December spreadsheet and checked its totals.";
        for reply in [
            "That fixed it.",
            "Please try again.",
            "No, go again.",
            "The spreadsheet still has the wrong totals.",
            "Please add notes to the spreadsheet.",
        ] {
            assert!(relates(reply, work), "{reply}");
        }
        for reply in [
            "What time is lunch?",
            "The violin sounds good.",
            "New task: fix the spreadsheet.",
            "Thanks, could you check a different project?",
            "The other thing is working.",
        ] {
            assert!(!relates(reply, work), "{reply}");
        }
        assert!(!relates("Looks good.", "Should I start the import?"));
    }

    #[test]
    fn preserves_qualifications_and_display_text() {
        let body = "Looks good. The spreadsheet header is still missing.";
        assert_eq!(
            visible_text(&format!("<message author=\"user\">\n{body}\n</message>")),
            body
        );
        assert_eq!(
            visible_text(&format!(
                "<USER_REQUEST>\n{body}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nlocal time\n</ADDITIONAL_METADATA>"
            )),
            body
        );
        assert!(relates(body, "I updated the spreadsheet header."));
    }

    #[test]
    fn quotes_only_the_recorded_user_child_and_bounds_unicode() {
        let session = Uuid::new_v4();
        let end_id = Uuid::new_v4();
        let reply_id = Uuid::new_v4();
        let hit: SearchMatch = serde_json::from_value(json!({
            "session_id":session,"message_id":end_id,"leaf_id":end_id,"project_ids":[],
            "block_index":0,"block_type":"text","title":"Manifest","harness":"pi","role":"assistant",
            "origin":"model","excerpt":"manifest","retrieved_by":["keyword"],"show_command":"",
            "url":format!("https://example.test/v1/messages/{end_id}")
        })).unwrap();
        let end: Message = serde_json::from_value(json!({
            "session_id":session,"id":end_id,"role":"assistant","origin":"model","sequence":1,
            "content":[{"type":"text","text":"I wrote the manifest."}],"truncated":false
        }))
        .unwrap();
        let text = format!("The manifest is still wrong. {}", "é".repeat(500));
        let mut reply: Message = serde_json::from_value(json!({
            "session_id":session,"id":reply_id,"conversation_parent_id":end_id,"role":"user",
            "origin":"native_user","sequence":2,"content":[{"type":"text","text":text}],"truncated":false
        })).unwrap();
        let Followup::LaterUserReply {
            excerpt,
            truncated,
            url,
            ..
        } = from_messages(&hit, &end, &reply)
        else {
            panic!("expected a linked reply");
        };
        assert!(truncated && text.starts_with(&excerpt));
        assert_eq!(excerpt.chars().count(), 400);
        assert_eq!(url, format!("https://example.test/v1/messages/{reply_id}"));
        reply.origin = Origin::Harness;
        assert!(matches!(
            from_messages(&hit, &end, &reply),
            Followup::Unknown
        ));
        reply.origin = Origin::NativeUser;
        reply.conversation_parent_id = Some(Uuid::new_v4());
        assert!(matches!(
            from_messages(&hit, &end, &reply),
            Followup::Unknown
        ));
    }
}
