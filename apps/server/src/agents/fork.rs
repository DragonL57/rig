//! A fork: an agent that starts with the main session's conversation as its last request sent
//! it, and with the turn that started the agent, but for a part of a split. Its first request then
//! begins as that one did, so the provider's prompt cache holds all of it, and it reads nothing
//! again the main agent has read.

use agent::conversation::Conversation;
use contracts::chat::{Chat, ChatError, Completion, Message, Request, TaskId, ToolCall};
use contracts::tool::ToolSpec;

use crate::server::label::label;
use crate::sync::lock;

/// How the calls of the turn that started the agent read in its copy of the conversation: their
/// results are the main session's, which this one never sees.
const BRANCHED: &str = "Not carried out in this copy of the conversation: it is the agent \
                        this turn started, and its task follows.";

/// The main session's latest exchange that calls `agents`: its request's messages, and the reply.
#[derive(Default, Clone)]
struct Exchange {
    asked: Vec<Message>,
    tools: Vec<ToolSpec>,
    reply: Option<Message>,
    task: TaskId,
    /// What the reply said and had done before the call.
    besides: Option<String>,
}

/// One request to make beside the main agent's.
pub(super) struct Beside {
    pub(super) conversation: Vec<Message>,
    /// Messages of the main agent's last request, whose marks the question keeps (C4).
    pub(super) prior: usize,
    /// Tools of that request: a different set would drop the prefix from the cache (C4).
    pub(super) tools: Vec<ToolSpec>,
    /// The main agent's task, whose requests go where its cache is.
    pub(super) task: TaskId,
}

/// One lock: a fork reads all of one exchange (R7).
#[derive(Default)]
pub(crate) struct Forks {
    last: std::sync::Mutex<Exchange>,
}

impl Forks {
    /// The conversation a fork starts with; none before the main session's first reply that
    /// calls `agents`.
    pub(super) fn conversation(&self) -> Option<Conversation> {
        Self::of(lock(&self.last).clone())
    }

    /// The same without the reply, for a part of a split: the parts begin as it ends, when no cache
    /// holds it yet, so each would pay for what all of them were asked. What else the reply said and
    /// did is told beside it ([`Forks::besides`]).
    pub(super) fn asked(&self) -> Option<Conversation> {
        let last = lock(&self.last).clone();
        Self::of(Exchange {
            reply: None,
            ..last
        })
    }

    /// What the reply said and had done before it called `agents`.
    pub(super) fn besides(&self) -> Option<String> {
        lock(&self.last).besides.clone()
    }

    /// `question` after what the main agent was last asked.
    pub(super) fn question(&self, question: String) -> Option<Beside> {
        let last = lock(&self.last).clone();
        let mut conversation = last.asked;
        let prior = conversation.len();
        (!conversation.is_empty()).then(|| {
            conversation.push(Message::User(question));
            Beside {
                conversation,
                prior,
                tools: last.tools,
                task: last.task,
            }
        })
    }

    fn of(exchange: Exchange) -> Option<Conversation> {
        let mut messages = exchange.asked;
        messages.extend(exchange.reply);
        (!messages.is_empty()).then(|| Conversation::of(messages, BRANCHED))
    }
}

/// The main session's chat model, which keeps for a fork each exchange that calls `agents`.
pub(crate) struct Recording<'a> {
    pub inner: &'a dyn Chat,
    pub forks: &'a Forks,
}

impl Chat for Recording<'_> {
    fn complete(&self, request: Request) -> Result<Completion, ChatError> {
        let completion = self.inner.complete(request)?;
        // A spawn runs while the calls of the reply that holds it are carried out, before the
        // main model is asked again: only that exchange is ever forked, and keeping every other
        // one would hold a second copy of the conversation for nothing.
        let called = |call: &ToolCall| call.name == super::spec::NAME;
        if let Some(at) = completion.calls.iter().position(called) {
            *lock(&self.forks.last) = Exchange {
                asked: request.conversation.to_vec(),
                tools: request.tools.to_vec(),
                reply: Some(completion.message()),
                task: request.task,
                besides: besides(&completion, at),
            };
        }
        Ok(completion)
    }
}

/// What the reply `completion` said, and the calls before its call `at`, which are carried out in
/// their order and so have ended by then; none when that call is all it holds.
fn besides(completion: &Completion, at: usize) -> Option<String> {
    let said = completion.text.as_deref().map(str::trim);
    let said = said.filter(|said| !said.is_empty());
    let did = completion.calls.iter().take(at).map(|call| {
        let label = label(&call.name, &call.arguments);
        format!("- {} {}", label.done, label.subject)
    });
    let did: Vec<String> = did.collect();
    let said = said.map(|said| format!("As the work was split, this was said: {said}"));
    let did = (!did.is_empty()).then(|| format!("And this was done:\n{}", did.join("\n")));
    let all: Vec<String> = said.into_iter().chain(did).collect();
    (!all.is_empty()).then(|| all.join("\n"))
}
