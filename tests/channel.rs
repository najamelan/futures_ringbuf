// Stream and Sink for any T, here mostly String, which isn't Copy:
//
// ✔ items arrive in order, through the halves and through one RingBuffer.
// ✔ the halves work from different threads: all items arrive in order, nothing hangs.
// ✔ closing or dropping the WriteHalf ends the stream after the remaining items.
// ✔ sending after close returns NotConnected.
// ✔ after dropping the ReadHalf, items that fit can be sent, then BrokenPipe instead of pending.
// ✔ a full buffer makes the sender wait, taking an item out wakes it.
// ✔ an empty buffer makes the receiver wait, sending an item wakes it.
// ✔ start_send without poll_ready on a full buffer returns an error instead of panicking.
// ✔ items still in the buffer are dropped with it.
// ✔ for u8, bytes written with AsyncWrite can be read as a Stream.
// ✔ the halves and RingBuffer are Unpin even when T isn't, so SinkExt and StreamExt work.
//
#![ cfg(not( target_arch = "wasm32" )) ]

use
{
	futures            :: { executor::block_on, AsyncWriteExt, Sink, SinkExt, Stream, StreamExt  } ,
	futures_ringbuf    :: { ReadHalf, RingBuffer, WriteHalf                                      } ,
	futures_test::task :: { new_count_waker                                                      } ,
	std                :: { future::Future, io, marker::PhantomPinned, pin::Pin                  } ,
	std                :: { sync::{ mpsc, Arc }, task::{ Context, Poll }, thread, time::Duration } ,
};



// Waiting for the end of a stream would hang if the end never came, so fail after a while instead.
//
fn run( fut: impl Future<Output = ()> + Send + 'static )
{
	let (tx, rx) = mpsc::channel();


	thread::spawn( move ||
	{
		block_on(fut);

		let _ = tx.send(());
	});


	match rx.recv_timeout( Duration::from_secs(30) )
	{
		Ok(()) => {}

		// The thread panicked, its message is in the output.
		//
		Err( mpsc::RecvTimeoutError::Disconnected ) => panic!( "failed" ) ,
		Err( mpsc::RecvTimeoutError::Timeout      ) => panic!( "hangs"  ) ,
	}
}



#[ test ]
//
fn in_order()
{
	run( async move
	{
		let (reader, mut writer) = RingBuffer::<String>::new(4).split();


		for word in ["one", "two", "three"]
		{
			writer.send( word.to_string() ).await.expect( "send" );
		}


		drop( writer );

		let got: Vec<String> = reader.collect().await;

		assert_eq!( got, ["one", "two", "three"] );
	})
}



#[ test ]
//
fn one_object()
{
	run( async move
	{
		let mut ring = RingBuffer::<String>::new(2);

		ring.send( "a".to_string() ).await.expect( "send" );
		ring.send( "b".to_string() ).await.expect( "send" );

		assert_eq!( ring.len()                  , 2         );
		assert_eq!( ring.next().await.as_deref(), Some("a") );
		assert_eq!( ring.next().await.as_deref(), Some("b") );

		SinkExt::close( &mut ring ).await.expect( "close" );

		assert_eq!( ring.next().await, None );
	})
}



// A small buffer, so both sides keep hitting full and empty and rely on being woken up.
//
#[ test ]
//
fn threads()
{
	for capacity in [1, 3, 1000]
	{
		let (mut reader, mut writer) = RingBuffer::<String>::new( capacity ).split();
		let (done_tx   , done_rx   ) = mpsc::channel();

		let write = thread::spawn( move ||
		{
			block_on( async move
			{
				for i in 0..20_000
				{
					writer.send( i.to_string() ).await.expect( "send" );
				}
			})
		});


		let read = thread::spawn( move ||
		{
			block_on( async move
			{
				let mut expect = 0;


				while let Some( item ) = reader.next().await
				{
					assert_eq!( item, expect.to_string() );

					expect += 1;
				}


				done_tx.send( expect ).expect( "send result" );
			})
		});


		// A lost wake up would hang forever, so don't wait forever.
		//
		let got = done_rx.recv_timeout( Duration::from_secs(60) ).expect( "reader finished in time" );

		write.join().expect( "join writer" );
		read.join().expect( "join reader" );

		assert_eq!( got, 20_000, "capacity {}", capacity );
	}
}



#[ test ]
//
fn close_writer()
{
	run( async move
	{
		let (mut reader, mut writer) = RingBuffer::<String>::new(4).split();

		writer.send( "last".to_string() ).await.expect( "send" );
		SinkExt::close( &mut writer ).await.expect( "close" );

		let err = writer.send( "more".to_string() ).await.expect_err( "send after close" );

		assert_eq!( err.kind()                    , io::ErrorKind::NotConnected );
		assert_eq!( reader.next().await.as_deref(), Some("last")                );
		assert_eq!( reader.next().await           , None                        );
	})
}



#[ test ]
//
fn drop_reader()
{
	let     (waker, _count)      = new_count_waker();
	let mut cx                   = Context::from_waker( &waker );
	let     (reader, mut writer) = RingBuffer::<String>::new(1).split();

	drop( reader );

	// Fits in the buffer.
	//
	assert!( matches!(Pin::new(&mut writer).poll_ready(&mut cx), Poll::Ready(Ok(()))) );


	Pin::new( &mut writer )

		.start_send( "fits".to_string() )
		.expect( "start_send" );


	// Polled by hand, so a regression fails instead of hanging.
	//
	match Pin::new( &mut writer ).poll_ready( &mut cx )
	{
		Poll::Ready( Err(e) ) => assert_eq!( e.kind(), io::ErrorKind::BrokenPipe ) ,
		other                 => panic!( "expected BrokenPipe, got: {other:?}" )   ,
	}
}



#[ test ]
//
fn wake_sender()
{
	let     (waker, count)           = new_count_waker();
	let mut cx                       = Context::from_waker( &waker );
	let     (mut reader, mut writer) = RingBuffer::<String>::new(1).split();

	assert!( Pin::new(&mut writer).poll_ready(&mut cx).is_ready() );


	Pin::new( &mut writer )

		.start_send( "a".to_string() )
		.expect( "start_send" );


	assert!( Pin::new(&mut writer).poll_ready(&mut cx).is_pending() );

	assert_eq!( count, 0 );

	assert!( matches!(Pin::new(&mut reader).poll_next(&mut cx), Poll::Ready(Some(_))) );

	assert_eq!( count, 1 );

	assert!( matches!(Pin::new(&mut writer).poll_ready(&mut cx), Poll::Ready(Ok(()))) );


	// And dropping the reader wakes a waiting sender too.
	//
	Pin::new( &mut writer )

		.start_send( "b".to_string() )
		.expect( "start_send" );


	assert!( Pin::new(&mut writer).poll_ready(&mut cx).is_pending() );

	drop( reader );

	assert_eq!( count, 2 );
}



#[ test ]
//
fn wake_receiver()
{
	let     (waker, count)           = new_count_waker();
	let mut cx                       = Context::from_waker( &waker );
	let     (mut reader, mut writer) = RingBuffer::<String>::new(1).split();

	assert!( Pin::new(&mut reader).poll_next(&mut cx).is_pending() );

	assert_eq!( count, 0 );


	Pin::new( &mut writer )

		.start_send( "a".to_string() )
		.expect( "start_send" );


	assert_eq!( count, 1 );

	assert!( Pin::new(&mut reader).poll_next(&mut cx).is_ready()   );
	assert!( Pin::new(&mut reader).poll_next(&mut cx).is_pending() );

	drop( writer );

	assert_eq!( count, 2 );

	assert!( matches!(Pin::new(&mut reader).poll_next(&mut cx), Poll::Ready(None)) );
}



#[ test ]
//
fn start_send_without_ready()
{
	let mut writer = RingBuffer::<String>::new(1).split().1;


	Pin::new( &mut writer )

		.start_send( "a".to_string() )
		.expect( "start_send" );


	let err = Pin::new( &mut writer )

		.start_send( "b".to_string() )
		.expect_err( "start_send on a full buffer" );


	assert_eq!( err.kind(), io::ErrorKind::WouldBlock );
}



#[ test ]
//
fn drop_items()
{
	let item = Arc::new(());


	block_on( async
	{
		let mut ring = RingBuffer::< Arc<()> >::new(4);

		ring.send( item.clone() ).await.expect( "send" );
		ring.send( item.clone() ).await.expect( "send" );

		assert_eq!( Arc::strong_count(&item), 3 );
	});


	assert_eq!( Arc::strong_count(&item), 1 );
}



#[ test ]
//
fn bytes_as_stream()
{
	run( async move
	{
		let (reader, mut writer) = RingBuffer::<u8>::new(8).split();

		writer.write_all( b"abc" ).await.expect( "write" );

		drop( writer );

		let got: Vec<u8> = reader.collect().await;

		assert_eq!( got, b"abc" );
	})
}



#[ test ]
//
fn unpin()
{
	fn unpin<T: Unpin>() {}


	unpin::< ReadHalf<PhantomPinned>   >();
	unpin::< WriteHalf<PhantomPinned>  >();
	unpin::< RingBuffer<PhantomPinned> >();


	fn stream_sink<T: Stream<Item = String> + Sink<String>>() {}


	stream_sink::< RingBuffer<String> >();
}
