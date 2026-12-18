// The blocking adapters, with the other end on another thread:
//
// ✔ blocking std::io::Write to an async reader: all data arrives in order, nothing hangs.
// ✔ async writer to a blocking std::io::Read.
// ✔ blocking send to blocking recv, with a type that isn't Copy.
// ✔ close and drop end the stream for the reader, writing after close returns NotConnected.
// ✔ after the reader is dropped, writes that fit succeed, then BrokenPipe instead of blocking forever.
// ✔ into_inner gives back the async half.
// ✔ inside an executor of the futures library it panics, as documented.
//
#![ cfg(not( target_arch = "wasm32" )) ]

use
{
	futures         :: { executor::block_on, AsyncReadExt, AsyncWriteExt, StreamExt    } ,
	futures_ringbuf :: { RingBuffer                                                    } ,
	std             :: { io::{ self, Read, Write }, sync::mpsc, thread, time::Duration } ,
};


fn pattern( len: usize ) -> Vec<u8>
{
	(0..len).map( |i| (i % 251) as u8 ).collect()
}



// Run f on a thread and fail if it doesn't finish in time, so a bug fails the test instead of
// hanging it.
//
fn within<R: Send + 'static>( f: impl FnOnce() -> R + Send + 'static ) -> R
{
	let (tx, rx) = mpsc::channel();

	thread::spawn( move ||
	{
		let _ = tx.send( f() );
	});

	match rx.recv_timeout( Duration::from_secs(30) )
	{
		Ok(r) => r,

		// The thread panicked, its message is in the output.
		//
		Err( mpsc::RecvTimeoutError::Disconnected ) => panic!( "failed" ) ,
		Err( mpsc::RecvTimeoutError::Timeout      ) => panic!( "hangs"  ) ,
	}
}



// A small buffer, so both sides keep waiting for each other.
//
#[ test ]
//
fn blocking_write_async_read()
{
	let (mut reader, writer) = RingBuffer::<u8>::new(7).split();
	let data                 = pattern( 100_000 );
	let expect               = data.clone();


	let write = thread::spawn( move ||
	{
		let mut writer = writer.into_blocking();

		for part in data.chunks(10)
		{
			writer.write_all( part ).expect( "write" );
		}

		// Dropping the writer ends the stream.
	});


	let got = within( move ||
	{
		block_on( async move
		{
			let mut got = Vec::new();

			reader.read_to_end( &mut got ).await.expect( "read" );

			got
		})
	});


	write.join().expect( "join writer" );

	assert!( got == expect );
}



#[ test ]
//
fn async_write_blocking_read()
{
	let (reader, mut writer) = RingBuffer::<u8>::new(7).split();
	let data                 = pattern( 100_000 );
	let expect               = data.clone();

	let write = thread::spawn( move ||
	{
		block_on( async move
		{
			for part in data.chunks(10)
			{
				writer.write_all( part ).await.expect( "write" );
			}
		})
	});


	let got = within( move ||
	{
		let mut reader = reader.into_blocking();
		let mut got    = Vec::new();

		reader.read_to_end( &mut got ).expect( "read" );
		got
	});


	write.join().expect( "join writer" );

	assert!( got == expect );
}



#[ test ]
//
fn send_recv()
{
	let (reader, writer) = RingBuffer::<String>::new(2).split();


	let send = thread::spawn( move ||
	{
		let mut writer = writer.into_blocking();

		for i in 0..10_000
		{
			writer.send( i.to_string() ).expect( "send" );
		}
	});


	let got = within( move ||
	{
		let mut reader = reader.into_blocking();
		let mut got    = Vec::new();


		while let Some( item ) = reader.recv()
		{
			got.push( item );
		}


		got
	});


	send.join().expect( "join sender" );

	assert_eq!( got.len(), 10_000 );

	assert!( got.iter().enumerate().all(|(i, item)| *item == i.to_string()) );
}



#[ test ]
//
fn close()
{
	within( ||
	{
		let     (reader, writer) = RingBuffer::<u8>::new(10).split();
		let mut writer           = writer.into_blocking();
		let mut reader           = reader.into_blocking();

		writer.write_all( b"hello" ).expect( "write" );
		writer.close();

		let err = writer.write( b"more" ).expect_err( "write after close" );

		assert_eq!( err.kind(), io::ErrorKind::NotConnected );

		let mut got = Vec::new();

		reader.read_to_end( &mut got ).expect( "read" );

		assert_eq!( got, b"hello" );

		// The writer is still there, but closed: the reader stays at the end of the stream.
		//
		assert_eq!( reader.read(&mut [0u8; 4]).expect("read"), 0 );
	});


	within( ||
	{
		let     (reader, writer) = RingBuffer::<String>::new(10).split();
		let mut writer           = writer.into_blocking();
		let mut reader           = reader.into_blocking();

		writer.send( "last".to_string() ).expect( "send" );
		writer.close();

		let err = writer.send( "more".to_string() ).expect_err( "send after close" );

		assert_eq!( err.kind()              , io::ErrorKind::NotConnected );
		assert_eq!( reader.recv().as_deref(), Some("last")                );
		assert_eq!( reader.recv()           , None                        );
	});
}



#[ test ]
//
fn drop_reader()
{
	within( ||
	{
		let     (reader, writer) = RingBuffer::<u8>::new(4).split();
		let mut writer           = writer.into_blocking();

		drop( reader );

		writer.write_all( b"abcd" ).expect( "write that fits" );

		let err = writer.write( b"e" ).expect_err( "write to a full buffer without reader" );

		assert_eq!( err.kind(), io::ErrorKind::BrokenPipe );
	});


	within( ||
	{
		let     (reader, writer) = RingBuffer::<String>::new(1).split();
		let mut writer           = writer.into_blocking();

		drop( reader );

		writer.send( "fits".to_string() ).expect( "send that fits" );

		let err = writer.send( "more".to_string() ).expect_err( "send to a full buffer without reader" );

		assert_eq!( err.kind(), io::ErrorKind::BrokenPipe );
	});
}



// The reader is woken when the blocking writer drops it while it's waiting.
//
#[ test ]
//
fn drop_reader_while_blocked()
{
	let (reader, writer) = RingBuffer::<u8>::new(1).split();


	let write = thread::spawn( move ||
	{
		let mut writer = writer.into_blocking();

		writer.write_all( b"a" ).expect( "write that fits" );

		// Blocks until the reader is dropped.
		//
		writer

			.write     ( b"b"                                    )
			.expect_err( "write to a full buffer without reader" )
			.kind      ()
	});


	thread::sleep( Duration::from_millis(100) );

	drop( reader );

	let kind = within( move || write.join().expect( "join writer" ) );

	assert_eq!( kind, io::ErrorKind::BrokenPipe );
}



#[ test ]
//
fn into_inner()
{
	within( ||
	{
		let     (reader, writer) = RingBuffer::<u8>::new(10).split();
		let mut writer           = writer.into_blocking();

		writer.write_all( b"abc" ).expect( "write" );

		let mut writer = writer.into_inner();
		let mut reader = reader.into_blocking().into_inner();
		let mut got    = [0u8; 3];


		block_on( async
		{
			writer.write_all( b"d" ).await.expect( "write" );
			reader.read_exact( &mut got ).await.expect( "read" );

			drop( writer );

			assert_eq!( reader.next().await, Some(b'd') );
			assert_eq!( reader.next().await, None       );
		});


		assert_eq!( &got, b"abc" );
	});
}



// Documented: blocking inside an executor of the futures library panics instead of waiting forever.
//
#[ test ]
#[ should_panic( expected = "cannot execute `LocalPool` executor from within another executor" ) ]
//
fn inside_executor_panics()
{
	let     (_reader, writer) = RingBuffer::<u8>::new(1).split();
	let mut writer            = writer.into_blocking();

	block_on( async
	{
		let _ = writer.write( b"a" );
	});
}
