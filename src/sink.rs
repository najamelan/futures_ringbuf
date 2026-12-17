use crate::{ import::*, RingBuffer, WriteHalf };



impl<T> Sink<T> for WriteHalf<T>
{
	type Error = io::Error;


	/// Will return `Poll::Pending` when the buffer is full. The reader wakes this task up when it takes
	/// an item out, or when it's dropped.
	///
	/// Returns a `io::ErrorKind::NotConnected` error after `poll_close`. When the
	/// [`ReadHalf`](crate::ReadHalf) has been dropped, items that fit in the buffer can still be sent,
	/// but when it's full, this returns a `io::ErrorKind::BrokenPipe` error instead of `Poll::Pending`,
	/// as nobody will make place anymore.
	//
	fn poll_ready( self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		let this = self.get_mut();


		if this.shared.closed.load( Acquire )
		{
			return Err( io::ErrorKind::NotConnected.into() ).into();
		}


		if !this.producer.is_full()
		{
			return Ok(()).into();
		}


		// The buffer is full. Store our waker so the reader can wake us up when it took an item out, or
		// when it's dropped. Only then check again, so we can't miss a pop or a drop in between.
		//
		this.shared.write_waker.register( cx.waker() );

		let reader_gone = this.shared.reader_gone.load( Acquire );

		if !this.producer.is_full()
		{
			Ok(()).into()
		}
		// Nobody will ever make place again.
		//
		else if reader_gone
		{
			Err( io::ErrorKind::BrokenPipe.into() ).into()
		}

		else { Poll::Pending }
	}



	/// Returns a `io::ErrorKind::NotConnected` error after `poll_close`, and a
	/// `io::ErrorKind::WouldBlock` error when the buffer is full because `poll_ready` wasn't called
	/// first. The item is lost in that case.
	//
	fn start_send( self: Pin<&mut Self>, item: T ) -> Result<(), io::Error>
	{
		let this = self.get_mut();


		if this.shared.closed.load( Acquire )
		{
			return Err( io::ErrorKind::NotConnected.into() );
		}


		if this.producer.push( item ).is_err()
		{
			return Err( io::Error::new
			(
				io::ErrorKind::WouldBlock                               ,
				"the buffer is full, call poll_ready before start_send" ,
			));
		}


		// If a reader is waiting for an item, wake them up.
		//
		this.shared.read_waker.wake();

		Ok(())
	}



	/// Items are in the buffer as soon as they are sent, this is a noop.
	//
	fn poll_flush( self: Pin<&mut Self>, _cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		Ok(()).into()
	}


	/// Closes the buffer. After this no more items can be sent into it. The reader can still take
	/// what is in the buffer and then gets the end of the stream. Dropping the `WriteHalf` does the same.
	/// This method is infallible.
	//
	fn poll_close( self: Pin<&mut Self>, _cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		self.close_buffer();

		Ok(()).into()
	}
}



impl<T> Sink<T> for RingBuffer<T>
{
	type Error = io::Error;


	/// See the impl on [`WriteHalf`].
	//
	fn poll_ready( self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		Sink::poll_ready( Pin::new(self.get_mut().writer_mut()), cx )
	}


	/// See the impl on [`WriteHalf`].
	//
	fn start_send( self: Pin<&mut Self>, item: T ) -> Result<(), io::Error>
	{
		Sink::start_send( Pin::new(self.get_mut().writer_mut()), item )
	}


	/// See the impl on [`WriteHalf`].
	//
	fn poll_flush( self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		Sink::poll_flush( Pin::new(self.get_mut().writer_mut()), cx )
	}


	/// See the impl on [`WriteHalf`].
	//
	fn poll_close( self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< Result<(), io::Error> >
	{
		Sink::poll_close( Pin::new(self.get_mut().writer_mut()), cx )
	}
}
