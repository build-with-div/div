//! Only use the session bus. It assigns unique senders and owns the
//! client connection that the portal uses to retire the input context.
use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

pub(super) fn serve(
    connect: impl std::future::Future<Output = Option<Connection>>,
    cancel: Receiver<()>,
    requests: Receiver<Request>,
    updates: &mpsc::Sender<Update>,
    window: &Weak<Window>,
) {
    // Drive zbus on this worker so the same unwind boundary also covers
    // its executor. An error drops our private connection and channels.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        async_io::block_on(future::or(
            async {
                let _ = cancel.recv().await;
            },
            async {
                let Some(connection) = limited(OPEN, connect).await else {
                    return;
                };
                let service = async {
                    if let Some(mut bus) = limited(OPEN, Bus::create(connection.clone())).await {
                        bus.run(requests, updates, window).await;
                    }
                };
                future::or(service, async {
                    loop {
                        connection.executor().tick().await;
                    }
                })
                .await;
            },
        ));
    }));
}

// Guard the initial reply as well as subsequent context traffic.
pub(super) async fn create_context(
    connection: &Connection,
    stream: &mut MessageStream,
) -> Option<Message> {
    let mut call = Message::method_call(ROOT, "CreateInputContext")
        .ok()?
        .interface("org.freedesktop.IBus.Portal")
        .ok()?
        .destination(PORTAL)
        .ok()?;
    if let Some(sender) = connection.unique_name() {
        call = call.sender(sender.as_str()).ok()?;
    }
    let call = call.build(&("Div",)).ok()?;
    connection.send(&call).await.ok()?;
    loop {
        let reply = receive(stream).await?;
        if reply.header().reply_serial() == Some(call.primary_header().serial_num()) {
            return (reply.message_type() == zbus::message::Type::MethodReturn).then_some(reply);
        }
    }
}

// Check the D-Bus header's a(yv) array before asking zbus to reconstruct
// a typed unique name. Header field 7 is SENDER. A private-bus well-known
// name here must retire the context, even if it arrives during a key.
pub(super) async fn receive(stream: &mut MessageStream) -> Option<Message> {
    let message = stream.next().await?.ok()?;
    {
        let fields = message.data().slice(12..);
        let (headers, _) = fields
            .deserialize::<Vec<(u8, zbus::zvariant::Value<'_>)>>()
            .ok()?;
        for (field, value) in headers {
            if field == 7 {
                let zbus::zvariant::Value::Str(name) = value else {
                    return None;
                };
                zbus::names::UniqueName::try_from(name.as_str()).ok()?;
            }
        }
    }
    Some(message)
}
