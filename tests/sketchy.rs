// What Sketchy does is random, but for a seed it's deterministic. These test what must hold whatever
// it decides:
//
// ✔ data gets through complete and in order, in both directions, also with close.
// ✔ it never fakes the end of the stream: a non-empty read or write never returns Ok(0).
// ✔ every Pending it makes up wakes the task, otherwise code under test would hang.
// ✔ the same seed gives the same behavior, so a failing test can be reproduced.
// ✔ it actually misbehaves: returns Pending and passes partial buffers.
//
#![ cfg(all( feature = "sketchy", not(target_arch = "wasm32") )) ]

use
{
	futures            :: { executor::block_on, join, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt } ,
	futures_ringbuf    :: { Endpoint, RingBuffer, Sketchy                                                } ,
	futures_test::task :: { new_count_waker                                                              } ,
	std                :: { pin::Pin, sync::mpsc, task::{ Context, Poll }, thread, time::Duration        } ,
};


fn pattern( len: usize ) -> Vec<u8>
{
	(0..len).map( |i| (i % 251) as u8 ).collect()
}



// Small buffers, so the endpoints also have to wait for each other. If Sketchy faked the end of the
// stream or forgot to wake the task, this would wait forever, so each seed runs on a thread with a
// time limit.
//
#[ test ]
//
fn data_gets_through()
{
	for seed in 0..20
	{
		let (tx, rx) = mpsc::channel();


		thread::spawn( move ||
		{
			exchange( seed );

			let _ = tx.send(());
		});


		match rx.recv_timeout( Duration::from_secs(30) )
		{
			Ok(()) => {}

			// The thread panicked, take its message from the output.
			//
			Err( mpsc::RecvTimeoutError::Disconnected ) => panic!( "seed {}: failed", seed ) ,
			Err( mpsc::RecvTimeoutError::Timeout      ) => panic!( "seed {}: hangs" , seed ) ,
		}
	}
}



fn exchange( seed: u64 )
{
	let     (a, b) = Endpoint::pair( 7, 7 );
	let mut a      = Sketchy::new( a, seed );
	let mut b      = Sketchy::new( b, seed + 1000 );
	let     a_data = pattern( 3000 );
	let     b_data = pattern( 2000 );


	// One direction at a time: with buffers this small, two sides that both write everything before
	// reading would wait for each other forever.
	//
	let (a_got, b_got) = block_on( async
	{
		let mut a_got = Vec::new();
		let mut b_got = Vec::new();

		let a_to_b = async
		{
			a.write_all( &a_data ).await.expect( "write a" );
			a.close().await.expect( "close a" );
		};

		let (_, read) = join!( a_to_b, b.read_to_end(&mut b_got) );

		read.expect( "read b" );

		let b_to_a = async
		{
			b.write_all( &b_data ).await.expect( "write b" );
			b.close().await.expect( "close b" );
		};

		let (_, read) = join!( b_to_a, a.read_to_end(&mut a_got) );

		read.expect( "read a" );

		(a_got, b_got)
	});


	assert!( a_got == b_data, "seed {}", seed );
	assert!( b_got == a_data, "seed {}", seed );
}



#[ derive( Debug, PartialEq ) ]
//
enum Outcome
{
	Pending        ,
	Ready( usize ) ,
}



// Poll Sketchy around a RingBuffer that is always ready: it's filled half way and every round writes and
// reads at most 10 bytes. So every Pending and every short count comes from Sketchy.
//
fn record( seed: u64 ) -> Vec<Outcome>
{
	let mut ring = RingBuffer::<u8>::new( 8192 );

	block_on( ring.write_all(&pattern(4000)) ).expect( "fill" );

	let mut sketchy        = Sketchy::new( ring, seed );
	let     (waker, count) = new_count_waker();
	let mut cx             = Context::from_waker( &waker );
	let mut outcomes       = Vec::new();
	let     data           = [7u8; 10];
	let mut buf            = [0u8; 10];


	// Checks the properties of one poll and records it.
	//
	let mut check = |poll: Poll< std::io::Result<usize> >, woken_before: usize, woken_after: usize| match poll
	{
		Poll::Pending =>
		{
			assert_eq!
			(
				woken_after                                ,
				woken_before + 1                           ,
				"seed {}: Pending without waking the task" ,
				seed                                       ,
			);

			outcomes.push( Outcome::Pending );
		}

		Poll::Ready( Ok(n) ) =>
		{
			assert_eq!( woken_after, woken_before, "seed {}", seed );

			assert!( n > 0 && n <= 10, "seed {}: returned {} for a buffer of 10", seed, n );

			outcomes.push( Outcome::Ready(n) );
		}

		Poll::Ready( Err(e) ) => panic!( "seed {}: {}", seed, e )
	};


	for _ in 0..200
	{
		let before = count.get();
		let poll   = Pin::new( &mut sketchy ).poll_write( &mut cx, &data );

		check( poll, before, count.get() );

		let before = count.get();
		let poll   = Pin::new( &mut sketchy ).poll_read( &mut cx, &mut buf );

		check( poll, before, count.get() );

		let before = count.get();
		let poll   = Pin::new( &mut sketchy ).poll_flush( &mut cx ).map_ok( |_| 10 );

		check( poll, before, count.get() );
	}


	outcomes
}



#[ test ]
//
fn wakes_and_never_ends()
{
	for seed in 0..20
	{
		record( seed );
	}
}


#[ test ]
//
fn reproducible()
{
	for seed in [0, 1, 265468510, u64::MAX]
	{
		assert_eq!( record(seed), record(seed), "seed {}", seed );
	}


	assert_ne!( record(1), record(2) );
}


#[ test ]
//
fn misbehaves()
{
	let outcomes = record( 265468510 );
	let pending  = outcomes.iter().filter( |o| **o == Outcome::Pending ).count();
	let partial  = outcomes.iter().filter( |o| matches!( o, Outcome::Ready(n) if *n < 10 ) ).count();
	let full     = outcomes.iter().filter( |o| **o == Outcome::Ready(10) ).count();

	assert!( pending > 0, "pending: {pending}" );
	assert!( partial > 0, "partial: {partial}" );
	assert!( full > 0   , "full: {full}"       );
}
