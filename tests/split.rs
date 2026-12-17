// Tested:
//
// ✔ the halves work from different threads: all data arrives in order, nothing hangs.
// ✔ dropping the WriteHalf lets the reader read the remaining data and then end.
// ✔ closing the WriteHalf does the same, writing after close returns NotConnected.
// ✔ writing an empty buffer returns Ok(0) instead of pending.
// ✔ after dropping the ReadHalf, writes that fit succeed, then BrokenPipe instead of pending.
// ✔ dropping the ReadHalf wakes up a writer that waits for place.
// ✔ RingBuffer, the halves and Endpoint are Send and Unpin.
//
#![ cfg(not( target_arch = "wasm32" )) ]

use
{
	futures            :: { executor::block_on, task::noop_waker, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt } ,
	futures_ringbuf    :: { Endpoint, ReadHalf, RingBuffer, WriteHalf                                                } ,
	futures_test::task :: { new_count_waker                                                                          } ,
	std                :: { io, pin::Pin, sync::mpsc, task::{ Context, Poll }, thread, time::Duration                } ,
};


fn pattern( len: usize ) -> Vec<u8>
{
	(0..len).map( |i| (i % 251) as u8 ).collect()
}



// A small buffer, so both sides keep hitting full and empty and rely on being woken up.
//
#[ test ]
//
fn threads()
{
	for (capacity, chunk) in [(7, 1), (7, 3), (7, 64), (1024, 100)]
	{
		let (mut reader, mut writer) = RingBuffer::<u8>::new( capacity ).split();
		let data                     = pattern( 20_000 );
		let expect                   = data.clone();
		let (done_tx, done_rx)       = mpsc::channel();


		let write = thread::spawn( move ||
		{
			block_on( async move
			{
				for part in data.chunks( chunk )
				{
					writer.write_all( part ).await.expect( "write" );
				}

				// Dropping the writer ends the stream.
			})
		});


		let read = thread::spawn( move ||
		{
			block_on( async move
			{
				let mut got = Vec::new();

				reader.read_to_end( &mut got ).await.expect( "read" );

				done_tx.send(got).expect( "send result" );
			})
		});


		// A lost wake up would hang forever, so don't wait forever.
		//
		let got = done_rx.recv_timeout( Duration::from_secs(60) ).expect( "reader finished in time" );

		write.join().expect( "join writer" );
		read.join().expect( "join reader" );

		assert_eq!( got.len(), expect.len(), "capacity {capacity}, chunk {chunk}" );

		assert!( got == expect, "capacity {}, chunk {}", capacity, chunk );
	}
}



#[ test ]
//
fn drop_writer()
{
	block_on( async
	{
		let (mut reader, mut writer) = RingBuffer::<u8>::new(10).split();

		writer.write_all( b"hello" ).await.expect( "write" );

		drop( writer );

		let mut got = Vec::new();

		reader.read_to_end( &mut got ).await.expect( "read" );

		assert_eq!( got, b"hello" );
	})
}



#[ test ]
//
fn close_writer()
{
	block_on( async
	{
		let (mut reader, mut writer) = RingBuffer::<u8>::new(10).split();

		writer.write_all( b"hello" ).await.expect( "write" );
		writer.close().await.expect( "close" );

		let err = writer.write( b"more" ).await.expect_err( "write after close" );

		assert_eq!( err.kind(), io::ErrorKind::NotConnected );

		let mut got = Vec::new();

		reader.read_to_end( &mut got ).await.expect( "read" );

		assert_eq!( got, b"hello" );
	})
}



// Writing nothing must not pend, even when the buffer is full.
//
#[ test ]
//
fn empty_write()
{
	let     waker = noop_waker();
	let mut cx    = Context::from_waker( &waker );
	let mut ring  = RingBuffer::<u8>::new(1);

	assert!( matches!(Pin::new(&mut ring).poll_write(&mut cx, &[] ), Poll::Ready(Ok(0))) );
	assert!( matches!(Pin::new(&mut ring).poll_write(&mut cx, &[1]), Poll::Ready(Ok(1))) );
	assert!( matches!(Pin::new(&mut ring).poll_write(&mut cx, &[] ), Poll::Ready(Ok(0))) );

	let mut buf = [0u8; 0];

	assert!( matches!(Pin::new(&mut ring).poll_read(&mut cx, &mut buf), Poll::Ready(Ok(0))) );
}



#[ test ]
//
fn drop_reader()
{
	block_on( async
	{
		let (reader, mut writer) = RingBuffer::<u8>::new(4).split();

		drop( reader );

		// Fits in the buffer, like on the send buffer of a socket.
		//
		writer.write_all( b"abcd" ).await.expect( "write that fits" );

		// Poll by hand, so a regression fails instead of hanging.
		//
		let     waker = noop_waker();
		let mut cx    = Context::from_waker( &waker );

		match Pin::new( &mut writer ).poll_write( &mut cx, b"e" )
		{
			Poll::Ready( Err(e) ) => assert_eq!( e.kind(), io::ErrorKind::BrokenPipe ) ,
			other                 => panic!( "expected BrokenPipe, got: {other:?}" )   ,
		}
	})
}



#[ test ]
//
fn drop_reader_wakes_writer()
{
	let     (waker, count)       = new_count_waker();
	let mut cx                   = Context::from_waker( &waker );
	let     (reader, mut writer) = RingBuffer::<u8>::new(1).split();

	assert!( matches!(Pin::new(&mut writer).poll_write(&mut cx, b"a"), Poll::Ready(Ok(1))) );
	assert!( Pin::new(&mut writer).poll_write(&mut cx, b"b").is_pending()                  );

	assert_eq!( count, 0 );

	drop( reader );

	assert_eq!( count, 1 );

	match Pin::new( &mut writer ).poll_write( &mut cx, b"b" )
	{
		Poll::Ready( Err(e) ) => assert_eq!( e.kind(), io::ErrorKind::BrokenPipe ) ,
		other                 => panic!( "expected BrokenPipe, got: {other:?}" )   ,
	}
}



// The libp2p crates move Endpoints into spawned tasks and need Send and Unpin. They are not Sync,
// because the halves of rtrb aren't.
//
#[ test ]
//
fn auto_traits()
{
	fn send_unpin<T: Send + Unpin>() {}


	send_unpin::< Endpoint       >();
	send_unpin::< RingBuffer<u8> >();
	send_unpin::< ReadHalf<u8>   >();
	send_unpin::< WriteHalf<u8>  >();
}
