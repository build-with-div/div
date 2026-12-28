//! A message whose header has a field or a flag that zbus doesn't know leaves
//! the connection open, as the D-Bus specification asks (RUSTSEC-2026-0724).
//! `vendor/zbus-v5` corrects this in the zbus that Div uses.
//!
//! A peer writes the messages to one end of a socket pair, so the tests need no
//! bus.

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;
    use std::io::Write;
    use std::os::unix::net::UnixStream;
    use zbus::blocking::{connection::Builder, Connection, MessageIterator};
    use zbus::zvariant::serialized::Context;
    use zbus::zvariant::{to_bytes, ObjectPath, Signature, Value, NATIVE_ENDIAN};
    use zbus::Message;

    /// Where a message's header holds its flags, the length of its fields, and
    /// the fields.
    const FLAGS: usize = 2;
    const FIELDS_LEN: usize = 12;
    const FIELDS: usize = 16;

    /// A connection, its peer, and the socket that the peer writes to.
    fn peers() -> (Connection, Connection, UnixStream) {
        let (client, server) = UnixStream::pair().unwrap();
        let socket = server.try_clone().unwrap();
        let guid = zbus::Guid::generate();
        let server = std::thread::spawn(move || {
            Builder::unix_stream(server)
                .server(guid)
                .unwrap()
                .p2p()
                .build()
                .unwrap()
        });
        let client = Builder::unix_stream(client).p2p().build().unwrap();
        (client, server.join().unwrap(), socket)
    }

    fn signal(name: &str) -> Vec<u8> {
        let message = Message::signal("/build/div/Test", "build.div.Test", name)
            .unwrap()
            .build(&"body")
            .unwrap();
        message.data().bytes().to_vec()
    }

    fn pad(bytes: &mut Vec<u8>) {
        bytes.resize(bytes.len().next_multiple_of(8), 0);
    }

    /// A signal with `field` before its other header fields, and after them.
    fn signal_with_field(name: &str, field: &[u8]) -> Vec<u8> {
        let message = signal(name);
        let len = u32::from_ne_bytes(message[FIELDS_LEN..FIELDS].try_into().unwrap());
        let (header, body) = message.split_at(FIELDS + len as usize);
        let body = &body[header.len().next_multiple_of(8) - header.len()..];

        let mut changed = message[..FIELDS].to_vec();
        changed.extend(field);
        pad(&mut changed);
        changed.extend(&header[FIELDS..]);
        pad(&mut changed);
        changed.extend(field);
        let len = u32::try_from(changed.len() - FIELDS).unwrap();
        changed[FIELDS_LEN..FIELDS].copy_from_slice(&len.to_ne_bytes());
        pad(&mut changed);
        changed.extend(body);
        changed
    }

    /// The next message is the signal `name`, whole.
    fn expect(messages: &mut MessageIterator, name: &str, case: &str) {
        let message = messages
            .next()
            .unwrap_or_else(|| panic!("{case}: the connection was closed before {name}"))
            .unwrap_or_else(|error| panic!("{case}: {error} in place of {name}"));
        let header = message.header();
        assert_eq!(header.member().unwrap(), name, "{case}");
        assert_eq!(header.path().unwrap(), "/build/div/Test", "{case}");
        assert_eq!(header.interface().unwrap(), "build.div.Test", "{case}");
        assert_eq!(
            message.body().deserialize::<&str>().unwrap(),
            "body",
            "{case}"
        );
    }

    /// The bytes of a header field that holds `value`.
    fn field(code: u8, value: Value<'_>) -> Vec<u8> {
        let context = Context::new_dbus(NATIVE_ENDIAN, 0);
        let field = to_bytes(context, &(code, value)).unwrap();
        field.bytes().to_vec()
    }

    #[test]
    fn unknown_header_fields_are_ignored() {
        let path = ObjectPath::try_from("/x").unwrap();
        let numbers: HashMap<&str, u32> = HashMap::from([("one", 1), ("two", 2)]);
        let cases = [
            ("a string", field(10, Value::from("text"))),
            ("a number", field(0x80, Value::from(1u32))),
            ("a byte, and the last code", field(255, Value::from(7u8))),
            ("a path", field(10, Value::from(path))),
            ("a signature", field(10, Value::from(Signature::U32))),
            (
                "a variant in a variant",
                field(10, Value::Value(Box::new(Value::from(1u64)))),
            ),
            ("an empty array", field(10, Value::from(Vec::<u64>::new()))),
            ("an array", field(10, Value::from(vec![1u64, 2]))),
            ("a dictionary", field(10, Value::from(numbers))),
            ("a structure", field(10, Value::from((1u8, "text", 2u64)))),
            // The message does not have the file descriptor of this handle,
            // which nobody may look for in a field that is ignored.
            (
                "a handle",
                [&[10, 1, b'h', 0][..], &7u32.to_ne_bytes()].concat(),
            ),
        ];
        for (case, field) in &cases {
            let (client, server, mut socket) = peers();
            let mut messages = MessageIterator::from(&client);
            socket
                .write_all(&signal_with_field("Changed", field))
                .unwrap();
            server
                .emit_signal(
                    None::<&str>,
                    "/build/div/Test",
                    "build.div.Test",
                    "Next",
                    &"body",
                )
                .unwrap();
            expect(&mut messages, "Changed", case);
            expect(&mut messages, "Next", case);
        }
    }

    #[test]
    fn unknown_header_flags_are_ignored() {
        let (client, _server, mut socket) = peers();
        let mut messages = MessageIterator::from(&client);
        let mut message = signal("Changed");
        message[FLAGS] |= 0xf8;
        socket.write_all(&message).unwrap();
        socket.write_all(&signal("Next")).unwrap();
        expect(&mut messages, "Changed", "flags");
        expect(&mut messages, "Next", "flags");
    }

    /// Code 0 is not a valid one, and neither is a field that runs past the end
    /// of the header, so these still end the connection.
    #[test]
    fn invalid_header_fields_are_errors() {
        for field in [
            field(0, Value::from(7u8)),
            // A string of 9000 bytes.
            [&[10, 1, b's', 0][..], &9000u32.to_ne_bytes(), b"x\0"].concat(),
            // A value of no type.
            vec![10, 0, 0],
        ] {
            let (client, _server, mut socket) = peers();
            let mut messages = MessageIterator::from(&client);
            socket
                .write_all(&signal_with_field("Changed", &field))
                .unwrap();
            assert!(messages.next().unwrap().is_err(), "{field:?}");
            assert!(messages.next().is_none(), "{field:?}");
        }
    }
}
