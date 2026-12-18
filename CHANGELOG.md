# futures_ringbuf Changelog

## [Unreleased]

  [Unreleased]: https://github.com/najamelan/futures_ringbuf/compare/0.5.0...dev

## [0.5.0] - 2026-12-17

  [0.5.0]: https://github.com/najamelan/futures_ringbuf/compare/0.4.0...0.5.0

### Changed

  - **BREAKING CHANGE**: The ring buffer is now from _rtrb_ instead of _ringbuf_, and `RingBuffer::split`
    returns its own `ReadHalf` and `WriteHalf`, instead of the halves of `AsyncReadExt::split` from futures.
    Those put the buffer behind a lock (`BiLock`), so a reader and a writer on different threads took turns.
    The new halves share only the lock-free buffer and atomic wakers. With one writer and one reader thread,
    this is 3 to 5 times faster for chunks up to a few KiB.

    If you call `split` on a `RingBuffer`, that code keeps compiling and now gets the new halves. Only code that
    writes out the type of the halves has to change, like a struct field or a function parameter:
    `futures::io::ReadHalf<RingBuffer<u8>>` becomes `futures_ringbuf::ReadHalf<u8>`, and the same for `WriteHalf`.
  - **BREAKING CHANGE**: `RingBuffer` and `Endpoint` are `Send`, but no longer `Sync`, because the halves of
    _rtrb_ aren't. Reading and writing takes `&mut`, so moving them into a task or thread only needs `Send`.
  - **BREAKING CHANGE**: You can no longer turn a buffer of the _ringbuf_ crate into a `RingBuffer` with `.into()`
    (the `From` impls for `HeapRb` and for its `Producer` and `Consumer` are gone). That was a way to fill a buffer
    with data before using it. Now create the `RingBuffer` and write the data into it, for example
    `ring.write_all( b"data" ).await` with `AsyncWriteExt`, or `send` with `SinkExt` for other types than `u8`.
    As long as the data fits in the buffer, this doesn't wait.
  - **BREAKING CHANGE**: Move to edition 2024, which needs Rust 1.85.
  - Update dependencies: _rand_ and _rand_chacha_ 0.10, and for the tests _asynchronous-codec_ 0.7.

### Added

  - `BlockingWriter` and `BlockingReader`, from `WriteHalf::into_blocking` and `ReadHalf::into_blocking`, for code that
    isn't async: they block the thread instead of returning `Pending`, and implement `std::io::Write` and
    `std::io::Read` for `u8`, with `send` and `recv` for any `T`. The other end can stay async
    ([#6](https://github.com/najamelan/futures_ringbuf/issues/6)). Not available on wasm.
  - `Stream<Item = T>` and `Sink<T>` for `RingBuffer<T>` and its halves, for any `T`. Until now only `u8` could be
    used, through `AsyncRead` and `AsyncWrite`. The split halves are a bounded, lock-free channel between one sender
    and one receiver. For `u8` both pairs of traits are implemented, so with both `AsyncWriteExt` and `SinkExt` in
    scope, `close` and `flush` are ambiguous: call them as `AsyncWriteExt::close( &mut ring )`.
  - Dropping the `WriteHalf` closes the buffer, so the reader gets the remaining data and then the end of the
    stream, instead of waiting forever.
  - When the `ReadHalf` is dropped, or the remote `Endpoint`, writes that still fit in the buffer succeed, like on
    the send buffer of a socket, but once it's full, they return `io::ErrorKind::BrokenPipe` instead of `Pending`
    forever.
  - A criterion benchmark for the throughput.

### Fixed

  - Writing an empty buffer returned `Pending` forever, now it returns `Ok(0)`.
  - The example for `Sketchy` was never compiled, and it didn't: it called `Dictator::seed`, which is a method,
    instead of `Dictator::new_seed`. Now it's a doc test.
  - The examples and the README no longer use the discontinued _async-std_.
  - Documentation that was out of date, CI and the release checklist.

## [0.4.0] - 2023-06-04

  [0.4.0]: https://github.com/najamelan/futures_ringbuf/compare/0.3.1...0.4.0
  
### Added 

  - **BREAKING CHANGE**: Update dependencies, including _ringbuf_ to version `0.3` and 
    _tokio-util_ to version `0.7`.
  - `Dictator.seed` method to read the seed used on creation.
  
### Changed 

  - Renamed `Dictator::seed` method to `new_seed`.

## [0.3.1]

  [0.3.1]: https://github.com/najamelan/futures_ringbuf/compare/0.3.0...0.3.1

### Updated
  - CONTRIBUTING.md
  - external_doc gets removed in rustdoc 1.54.

### Fixed
  - Move CI to github actions


## [0.3.0] - 2020-11-03

  [0.3.0]: https://github.com/najamelan/futures_ringbuf/compare/0.2.1...0.3.0

## Removed
  - **BREAKING CHANGE**: Get rid of tokio version of traits in favor of `tokio_util::compat`.
  - **BREAKING CHANGE**: Get rid of feature flags.

## Added
  - `Sketchy`: A way to randomize behavior of network mocks.

## [0.2.1] - 2020-04-15

  [0.2.1]: https://github.com/najamelan/futures_ringbuf/compare/0.2.0...0.2.1

### Updated
  - Update to futures_codec 0.4.

### Fixed
  - fix docs to not break on stable.
  - fix CI configuration.


## [0.2.0] - 2019-01-15

  [0.2.0]: https://github.com/najamelan/futures_ringbuf/compare/0.1.7...0.2.0

### Added
  - Implement tokio AsyncRead/Write. This is behind a feature flag.


## [0.1.7] - 2019-11-12

  [0.1.7]: https://github.com/najamelan/futures_ringbuf/compare/0.1.6...0.1.7

### Updated
  - Update to ringbuf 0.2.

### Fixed
  - Fix a bug where a waker wasn't woken up in endpoint when the connection get's closed.


## [0.1.6] - 2019-11-12

  [0.1.6]: https://github.com/najamelan/futures_ringbuf/compare/0.1.5...0.1.6

### Updated
  - Update to futures 0.3.
  - Test on stable as well as nightly.


## [0.1.5] - 2019-10-10

  [0.1.5]: https://github.com/najamelan/futures_ringbuf/compare/0.1.4...0.1.5

### Added
  - Add Endpoint to mock full duplex connection.


## [0.1.4] - 2019-09-29

  [0.1.4]: https://github.com/najamelan/futures_ringbuf/compare/0.1.3...0.1.4

### Fixed
  - cleanup readme
  - fix wasm tests

## [0.1.3] - 2019-09-28

  [0.1.3]: https://github.com/najamelan/futures_ringbuf/compare/0.1.2...0.1.3

### Updated
  - update dependencies

### Fixed
  - fix docs.rs readme

## [0.1.2] - 2019-08-15

  [0.1.2]: https://github.com/najamelan/futures_ringbuf/compare/0.1.1...0.1.2

### Fixed
- fix category slug that was lost in git history

## [0.1.1] - 2019-08-15

  [0.1.1]: https://github.com/najamelan/futures_ringbuf/compare/0.1.0...0.1.1

### Updated
- test wasm support on CI
- update dependencies that merged bug fixes since yesterday

## [0.1.0] - 2019-08-14

- initial release.


