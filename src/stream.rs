use crate::{ import::*, ReadHalf, RingBuffer };



impl<T> Stream for ReadHalf<T>
{
	type Item = T;


	/// Will return `Poll::Pending` when the buffer is empty. The writer wakes this task up when it sends
	/// an item, closes or is dropped.
	///
	/// Returns `Poll::Ready( None )` when the writer is closed or dropped and all items have been
	/// read.
	//
	fn poll_next( self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< Option<T> >
	{
		let this = self.get_mut();


		if let Ok( item ) = this.consumer.pop()
		{
			// If a writer is waiting for place in the buffer, wake them.
			//
			this.shared.write_waker.wake();
			return Poll::Ready( Some(item) );
		}


		// Store this waker so that the writer can wake us up after they sent something or closed.
		// Only then check closed and try again, so we can't miss a send or close that happens in between.
		// The writer sends everything before closing, so once we see closed, all items are in the buffer.
		//
		this.shared.read_waker.register( cx.waker() );

		let closed = this.shared.closed.load( Acquire );

		if let Ok( item ) = this.consumer.pop()
		{
			this.shared.write_waker.wake();

			Poll::Ready( Some(item) )
		}
		// End of stream.
		//
		else if closed { Poll::Ready( None ) }

		else { Poll::Pending }
	}



	fn size_hint( &self ) -> (usize, Option<usize>)
	{
		( self.len(), None )
	}
}



impl<T> Stream for RingBuffer<T>
{
	type Item = T;


	/// See the impl on [`ReadHalf`].
	//
	fn poll_next( self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< Option<T> >
	{
		Stream::poll_next( Pin::new(self.get_mut().reader_mut()), cx )
	}


	fn size_hint( &self ) -> (usize, Option<usize>)
	{
		( self.len(), None )
	}
}
