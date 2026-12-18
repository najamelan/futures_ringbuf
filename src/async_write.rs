use crate::{ import::*, RingBuffer, WriteHalf };



impl AsyncWrite for WriteHalf<u8>
{
	/// Will return Poll::Pending when the buffer is full. AsyncRead impl will wake up this task
	/// when new place is made.
	/// This method returns a `io::ErrorKind::NotConnected` error if called after `poll_close`.
	///
	/// When the [`ReadHalf`](crate::ReadHalf) has been dropped, writes that fit in the buffer still
	/// succeed, but when it's full, this returns a `io::ErrorKind::BrokenPipe` error instead of
	/// `Poll::Pending`, as nobody will make place anymore.
	//
	fn poll_write( self: Pin<&mut Self>, cx: &mut Context<'_>, src: &[u8] ) -> Poll< Result<usize, io::Error> >
	{
		let this = self.get_mut();


		if this.shared.closed.load( Acquire )
		{
			return Err( io::ErrorKind::NotConnected.into() ).into();
		}


		if src.is_empty()
		{
			return Poll::Ready( Ok(0) );
		}


		let wrote = this.producer.push_partial_slice(src).0.len();


		if wrote != 0
		{
			// If a reader is waiting for data, now that we wrote, wake them up.
			//
			this.shared.read_waker.wake();
			return Poll::Ready( Ok(wrote) );
		}


		// The buffer is full. Store our waker so readers can wake us up when they have consumed some data,
		// or when the reader is dropped. Only then check again, so we can't miss a read or a drop that
		// happens in between.
		//
		this.shared.write_waker.register( cx.waker() );

		let reader_gone = this.shared.reader_gone.load( Acquire );
		let wrote       = this.producer.push_partial_slice(src).0.len();

		if wrote != 0
		{
			this.shared.read_waker.wake();

			Poll::Ready( Ok(wrote) )
		}
		// Nobody will ever make place again.
		//
		else if reader_gone
		{
			Err( io::ErrorKind::BrokenPipe.into() ).into()
		}

		else { Poll::Pending }
	}



	/// We are always flushed, this is a noop.
	/// This method is infallible.
	//
	fn poll_flush( self: Pin<&mut Self>, _cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		Ok(()).into()
	}


	/// Closes the stream. After this no more data can be send into it. The reader can still read
	/// what is in the buffer and then gets the end of the stream. Dropping the `WriteHalf` does the same.
	/// This method is infallible.
	//
	fn poll_close( self: Pin<&mut Self>, _cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		self.close_buffer();

		Ok(()).into()
	}
}



impl AsyncWrite for RingBuffer<u8>
{
	/// See the impl on [`WriteHalf`].
	//
	fn poll_write( self: Pin<&mut Self>, cx: &mut Context<'_>, src: &[u8] ) -> Poll< Result<usize, io::Error> >
	{
		AsyncWrite::poll_write( Pin::new(self.get_mut().writer_mut()), cx, src )
	}


	/// See the impl on [`WriteHalf`].
	//
	fn poll_flush( self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		AsyncWrite::poll_flush( Pin::new(self.get_mut().writer_mut()), cx )
	}


	/// See the impl on [`WriteHalf`].
	//
	fn poll_close( self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		AsyncWrite::poll_close( Pin::new(self.get_mut().writer_mut()), cx )
	}
}



#[ cfg( test ) ]
//
mod tests
{
	// What's tested:
	//
	// ✔ writing to empty buffer
	// ✔ writing to half full
	// ✔ writing to full
	// ✔ setting the waker
	// ✔ the waker being woken up by a read
	// ✔ the waker from a reader is woken up when closing the writer
	// ✔ writing again after a read on the full buffer
	// ✔ writing to a closed buffer
	//
	use crate::{ import::{ *, assert_eq }, RingBuffer };



	#[ test ]
	//
	fn async_write()
	{
		block_on( async
		{
			let mut ring = RingBuffer::<u8>::new(2);

			assert!(  ring.is_empty() );
			assert!( !ring.is_full()  );
			assert_eq!( ring.len()      , 0 );
			assert_eq!( ring.remaining(), 2 );

			// write 1
			//
			let arr = *b"a";

			AsyncWriteExt::write( &mut ring, &arr ).await.expect( "write" );

			assert!( !ring.is_empty() );
			assert!( !ring.is_full()  );
			assert_eq!( ring.len()      , 1                                         );
			assert_eq!( ring.remaining(), 1                                         );
			assert_eq!( b'a'            , ring.reader_mut().consumer.pop().unwrap() );

			// write 2
			//
			let arr = *b"b";

			AsyncWriteExt::write( &mut ring, &arr ).await.expect( "write" );

			let arr = *b"c";

			AsyncWriteExt::write( &mut ring, &arr ).await.expect( "write" );

			assert!( !ring.is_empty() );
			assert!(  ring.is_full()  );
			assert_eq!( ring.len()      , 2                                         );
			assert_eq!( ring.remaining(), 0                                         );
			assert_eq!( b'b'            , ring.reader_mut().consumer.pop().unwrap() );
			assert_eq!( b'c'            , ring.reader_mut().consumer.pop().unwrap() );

			// write 3
			//
			let arr = *b"d";

			AsyncWriteExt::write( &mut ring, &arr ).await.expect( "write" );

			let arr = *b"e";

			AsyncWriteExt::write( &mut ring, &arr ).await.expect( "write" );

			let     (waker, count) = new_count_waker();
			let mut cx             = Context::from_waker( &waker );
			let     arr            = *b"f";

			assert!(  AsyncWrite::poll_write(Pin::new(&mut ring), &mut cx, &arr).is_pending() );
			assert!( !ring.is_empty()                                                         );
			assert!(  ring.is_full()                                                          );
			assert_eq!( ring.len()      , 2 );
			assert_eq!( ring.remaining(), 0 );

			// Pop 1 and try writing again
			//
			let mut read_buf = [0u8; 1];


			assert_eq!
			(
				1,

				AsyncReadExt::read(&mut ring, &mut read_buf)
					.await
					.unwrap(),
			);


			assert_eq!( b'd' , read_buf[0] );
			assert_eq!( count, 1           );

			assert!( !ring.is_empty() );
			assert!( !ring.is_full()  );
			assert_eq!( ring.len()      , 1 );
			assert_eq!( ring.remaining(), 1 );

			AsyncWriteExt::write( &mut ring, &arr ).await.expect( "write" );

			assert!( !ring.is_empty() );
			assert!(  ring.is_full()  );
			assert_eq!( ring.len()      , 2 );
			assert_eq!( ring.remaining(), 0 );
		})
	}



	#[ test ]
	//
	fn close_wake_reader()
	{
		block_on( async
		{
			let mut ring           = RingBuffer::<u8>::new(2);
			let     (waker, count) = new_count_waker();
			let mut cx             = Context::from_waker( &waker );
			let mut read_buf       = [0u8; 1];

			assert!( AsyncRead::poll_read(Pin::new(&mut ring), &mut cx, &mut read_buf).is_pending() );

			assert_eq!( count, 0 );

			AsyncWriteExt::close( &mut ring ).await.expect( "close" );

			assert_eq!( count, 1 );

			assert_eq!
			(
				AsyncReadExt::read(&mut ring, &mut read_buf)
					.await
					.expect("read"),

				0,
			);
		})
	}



	#[ test ]
	//
	fn closed_write()
	{
		block_on( async
		{
			let mut ring = RingBuffer::<u8>::new(2);

			AsyncWriteExt::close( &mut ring ).await.unwrap();

			let arr = *b"a";


			assert_eq!
			(
				AsyncWriteExt::write(&mut ring, &arr)
					.await
					.unwrap_err()
					.kind(),

				io::ErrorKind::NotConnected,
			);


			// Should be the same
			//
			assert_eq!
			(
				AsyncWriteExt::write(&mut ring, &arr)
					.await
					.unwrap_err()
					.kind(),

				io::ErrorKind::NotConnected,
			);
		})
	}
}
