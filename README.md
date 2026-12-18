# futures_ringbuf

[![standard-readme compliant](https://img.shields.io/badge/readme%20style-standard-brightgreen.svg?style=flat-square)](https://github.com/RichardLitt/standard-readme)
[![Build Status](https://github.com/najamelan/futures_ringbuf/workflows/ci/badge.svg?branch=master)](https://github.com/najamelan/futures_ringbuf/actions)
[![Docs](https://docs.rs/futures_ringbuf/badge.svg)](https://docs.rs/futures_ringbuf)
[![crates.io](https://img.shields.io/crates/v/futures_ringbuf.svg)](https://crates.io/crates/futures_ringbuf)


> A ringbuffer that implements AsyncRead/AsyncWrite, and Stream/Sink for any type.

It can be used for testing async network crates cross-platform without having to make TCP connections. The crate provides a type `Endpoint` which allows creating both ends of a fake network stream with a ringbuffer in each direction.
It facilitates testing more complex situations like back pressure.

It can also be used as an in memory buffer for communicating between async tasks or threads. The reading and writing
halves don't lock each other, so they can run on different threads at full speed.

There are currently 2 versions of the AsyncRead/Write traits. The _futures-rs_ version and the _tokio_ version. This crate implements the futures version. You can get the tokio version by using [`tokio_util::compat`](https://docs.rs/tokio-util/latest/tokio_util/compat/index.html).

Data in transit is held in a lock-free ring buffer from the [rtrb crate](https://crates.io/crates/rtrb).

When the `sketchy` feature is enabled, a type [`Sketchy`] is available that randomizes the behavior of the in memory buffers which would otherwise always be ready which isn't very realistic for testing code that will run against actual network connections later. This will randomly return pending and fill only partial buffers.

## Table of Contents

- [Install](#install)
   - [Upgrade](#upgrade)
   - [Dependencies](#dependencies)
   - [Features](#features)
- [Security](#security)
- [Usage](#usage)
   - [WASM](#wasm)
   - [Basic Example](#basic-example)
   - [Endpoint](#endpoint)
   - [Endpoint Example](#endpoint-example)
- [API](#api)
- [Contributing](#contributing)
   - [Code of Conduct](#code-of-conduct)
- [License](#license)


## Install
With [cargo add](https://github.com/killercup/cargo-edit):
`cargo add futures_ringbuf`

With [cargo yaml](https://gitlab.com/storedbox/cargo-yaml):
```yaml
dependencies:

   futures_ringbuf: ^0.5
```

With raw Cargo.toml
```toml
[dependencies]

    futures_ringbuf = "^0.5"
```

### Upgrade

Please check out the [changelog](https://github.com/najamelan/futures_ringbuf/blob/master/CHANGELOG.md) when upgrading.


### Dependencies

This crate has few dependencies. Cargo will automatically handle its dependencies for you.

### Features

The `sketchy` feature will turn on the `Sketchy` type which allows randomly changing the behavior of an async stream to enable testing situations that occur on an actual network like timing out, processing only partial buffers, pending, ...

## Security

This crate uses `#![ forbid(unsafe_code) ]`, but its dependencies use quite some unsafe. The ring buffer itself comes from
[`rtrb`](https://docs.rs/rtrb), which is tested with Miri and ThreadSanitizer. A lot of unsafe code is present in the futures
library, which I haven't reviewed.


## Usage

The crate provides a `RingBuffer<u8>` struct which implements `AsyncRead`/`AsyncWrite` from the futures library.
Used as one object, you read back what you wrote. With `RingBuffer::split` you get a `ReadHalf` and a `WriteHalf`,
which you can treat as both ends of a network connection, from different tasks or threads. They don't lock: the
buffer is a lock-free single producer, single consumer ring buffer from [`rtrb`](https://docs.rs/rtrb).

The reader will return `Poll::Pending` when the buffer is empty, and the writer when the buffer is full. They will
wake each other up when new data/space is available. Closing or dropping the `WriteHalf` ends the stream: the reader
gets the remaining data and then `Ok(0)`. When the `ReadHalf` is dropped, writes that still fit in the buffer succeed,
like on the send buffer of a socket, but once it's full, the writer gets a `BrokenPipe` error instead of waiting forever.

To put data in the buffer before using it, just write it: as long as it fits, writing returns right away.

`Endpoint` combines two ring buffers into a duplex connection, to mock a network connection.

If you want to play with `std::io::Read`/`std::io::Write`, check out the `rtrb` crate directly, as its `Producer` and
`Consumer` types implement these traits, so I didn't include them here.

For other types than `u8`, `AsyncRead`/`AsyncWrite` don't apply, as they are defined on bytes. Instead, `RingBuffer<T>`
and its halves implement `Stream<Item = T>` and `Sink<T>` for any `T`, which makes the split halves a bounded, lock-free
channel between one sender and one receiver. They behave like the bytes: the stream ends after the remaining items when the
`WriteHalf` is closed or dropped, and a full buffer without `ReadHalf` returns a `BrokenPipe` error.

For `u8` both are implemented. If you import both `AsyncWriteExt` and `SinkExt`, methods they share like `close` and
`flush` are ambiguous, so call them as `AsyncWriteExt::close( &mut ring )`.

For code that isn't async, `WriteHalf::into_blocking` and `ReadHalf::into_blocking` give a `BlockingWriter` and a
`BlockingReader`, which block the thread instead of returning `Pending`. They implement `std::io::Write` and
`std::io::Read` for `u8`, and have `send` and `recv` for any `T`. The other end can stay async, so a thread that isn't
async can feed an async task, or the other way around. Don't use them in async code: inside an executor of the futures
library they panic, and on other executors they block a thread the executor needs. They are not available on wasm,
where the main thread can't block.


### WASM

This crate works on WASM. See the [integration test](https://github.com/najamelan/futures_ringbuf/tree/master/tests/wasm.rs) for some code.


### Basic example

```rust
//! Frame a RingBuf with futures_codec. This example shows how the sending task will
//! block when the buffer is full. When a reader consumes the buffer, the sender is woken up.
//!
//! Run with `cargo run --example basic`.
//
use
{
   futures_ringbuf    :: { *                                            } ,
   futures            :: { SinkExt, StreamExt, executor::block_on, join } ,
   asynchronous_codec :: { Framed, LinesCodec                           } ,
};


fn main()
{
   block_on( run() );
}


async fn run()
{
   let mock = RingBuffer::new( 13 );
   let (mut writer, mut reader) = Framed::new( mock, LinesCodec{} ).split();


   let send_task = async move
   {
      writer.send( "Hello World\n".to_string() ).await.expect( "send" );
      println!( "sent first line" );

      writer.send( "Second line\n".to_string() ).await.expect( "send" );
      println!( "sent second line" );

      writer.close().await.expect( "close sender" );
      println!( "sink closed" );
   };


   let receive_task = async move
   {
      // If we would return here, the second line will never get sent
      // because the buffer is full.
      //
      // return;

      while let Some(msg) = reader.next().await.transpose().expect( "receive message" )
      {
         println!( "Received: {:#?}", msg );
      }
   };


   // Poll them in concurrently
   //
   join!( send_task, receive_task );
}
```


### Endpoint

When using one ringbuffer, we get both ends of one connection. If we want a more realistic duplex connection, we
need two ringbuffers, with one endpoint reading from the ringbuffer the other endpoint is writing to. Tasks need
to be woken up correctly when new data or space becomes available... To facilitate this, an `Endpoint` type is provided which will take care of this setup for you.


### Endpoint example

```rust
use
{
   futures_ringbuf :: { *                                               } ,
   futures         :: { AsyncWriteExt, AsyncReadExt, executor::block_on } ,
};


fn main()
{
   block_on( run() );
}


async fn run()
{
   // Buffer of 10 bytes in each direction. The buffer size always refers to the writing side, so here
   // the first 10 means the server can write 10 bytes before it's buffer is full.
   // When it's full it will return pending on writing and when it's empty it returns
   // pending on reading.
   //
   let (mut server, mut client) = Endpoint::pair( 10, 10 );

   let     data = vec![ 1,2,3 ];
   let mut read = [0u8;3];

   server.write( &data ).await.expect( "write" );

   let n = client.read( &mut read ).await.expect( "read" );

   assert_eq!( n   , 3                 );
   assert_eq!( read, vec![ 1,2,3 ][..] );
}
```


## API

API documentation can be found on [docs.rs](https://docs.rs/futures_ringbuf).


## Contributing

Please check out the [contribution guidelines](https://github.com/najamelan/futures_ringbuf/blob/master/CONTRIBUTING.md).


### Testing

`cargo test`, and `ci/wasm.bash` for the tests on wasm.

`cargo bench` measures the throughput, across threads and on one thread.

On WASM, after [installing wasm-pack](https://rustwasm.github.io/wasm-pack/):

`wasm-pack test --firefox --headless`

or

`wasm-pack test --chrome --headless`

### Code of conduct

Any of the behaviors described in [point 4 "Unacceptable Behavior" of the Citizens Code of Conduct](http://citizencodeofconduct.org/#unacceptable-behavior) are not welcome here and might get you banned. If anyone including maintainers and moderators of the project fail to respect these/your limits, you are entitled to call them out.

## License

[Unlicence](https://unlicense.org/)

