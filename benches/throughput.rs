//! How fast data goes through a RingBuffer, with `cargo bench`.
//!
//! - threads: the halves of a split RingBuffer, with one writer thread and one reader thread.
//! - single: the RingBuffer as one object on one thread, writing a chunk and reading it back.
//!
//! Both for several chunk sizes. The reader reads in chunks of the same size.
//
use
{
	criterion       :: { criterion_group, criterion_main, BenchmarkId, Criterion, Throughput } ,
	futures         :: { executor::block_on, AsyncReadExt, AsyncWriteExt                     } ,
	futures_ringbuf :: { RingBuffer                                                          } ,
	std             :: { hint::black_box, thread                                             } ,
};


const CAPACITY: usize = 64 * 1024;
const TOTAL   : usize = 8 * 1024 * 1024;
// Across threads, so starting the threads doesn't weigh on the result.
//
const TOTAL_MT: usize = 64 * 1024 * 1024;
const CHUNKS  : [usize; 3] = [16, 1024, 16 * 1024];


fn threads( c: &mut Criterion )
{
	let mut group = c.benchmark_group( "threads" );

	group.throughput( Throughput::Bytes(TOTAL_MT as u64) );

	group.sample_size(10);


	for chunk in CHUNKS
	{
		group.bench_with_input( BenchmarkId::from_parameter(chunk), &chunk, |b, &chunk| b.iter( || transfer( chunk ) ) );
	}


	group.finish();
}



// Send TOTAL_MT bytes from a writer thread to the reader on this thread.
//
fn transfer( chunk: usize )
{
	let (mut reader, mut writer) = RingBuffer::<u8>::new( CAPACITY ).split();
	let data                     = vec![7u8; chunk];


	let write = thread::spawn( move ||
	{
		block_on( async move
		{
			for _ in 0..TOTAL_MT / chunk
			{
				writer.write_all( black_box(&data) ).await.expect( "write" );
			}

			// Dropping the writer ends the stream.
		})
	});


	block_on( async
	{
		let mut buf  = vec![0u8; chunk];
		let mut read = 0;


		loop
		{
			let n = reader.read( &mut buf ).await.expect( "read" );

			if n == 0 { break }

			read += n;

			black_box( &buf );
		}


		assert_eq!( read, TOTAL_MT / chunk * chunk );
	});


	write.join().expect( "join writer" );
}



fn single( c: &mut Criterion )
{
	let mut group = c.benchmark_group( "single" );

	group.throughput( Throughput::Bytes(TOTAL as u64) );


	for chunk in CHUNKS
	{
		group.bench_with_input( BenchmarkId::from_parameter(chunk), &chunk, |b, &chunk|
		{
			let mut ring = RingBuffer::<u8>::new( CAPACITY );
			let     data = vec![7u8; chunk];
			let mut buf  = vec![0u8; chunk];

			b.iter( ||
			{
				block_on( async
				{
					for _ in 0..TOTAL / chunk
					{
						ring.write_all( black_box(&data) ).await.expect( "write" );
						ring.read_exact( &mut buf ).await.expect( "read" );

						black_box( &buf );
					}
				})
			})
		});
	}


	group.finish();
}


criterion_group!( benches, threads, single );
criterion_main!( benches );
