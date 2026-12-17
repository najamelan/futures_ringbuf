use crate::{ import::*, ReadHalf, RingBuffer, WriteHalf };


/// Represents a network endpoint. This is for duplex connection mocking. Each direction has a separate
/// ringbuffer and one buffer's readhalf is connected to the other buffer's writehalf in order to simulate
/// a duplex connection.
///
/// The main way to create this is to call `Endpoint::pair` which returns a tuple of endpoints, and which
/// let's you specify the buffer size for each direction.
///
/// Endpoint implements AsyncRead/AsyncWrite so you can feed it to interfaces that need those combined in
/// a single type.
///
/// By setting the buffer size precisely, one can simulate back pressure. Endpoint will return Pending on writes
/// when full and on reads when empty.
///
/// When calling close on an endpoint, any further writes on that endpoint will return [`std::io::ErrorKind::NotConnected`]
/// and any reads on the other endpoint will continue to empty the buffer and then return `Ok(0)`. `Ok(0)` means
/// no new data will ever appear, unless you passed in a zero sized buffer.
///
/// If the remote endpoint is pending on a read, the task will be woken up when calling `close` or dropping
/// this endpoint.
///
/// When the remote endpoint is dropped, writes on this one that still fit in the buffer succeed, like on the
/// send buffer of a socket, but once it's full they return [`std::io::ErrorKind::BrokenPipe`] instead of
/// `Pending`, so a task doesn't wait forever for a peer that is gone.
//
#[ derive( Debug ) ]
//
pub struct Endpoint
{
	writer: WriteHalf<u8> ,
	reader: ReadHalf <u8> ,
}



impl Endpoint
{
	/// Create a pair of endpoints, specifying the buffer size for each one. The buffer size corresponds
	/// to the buffer the respective endpoint writes to. The other will read from this one.
	///
	/// # Panics
	///
	/// When a buffer size is zero.
	//
	pub fn pair( a_buf: usize, b_buf: usize ) -> (Endpoint, Endpoint)
	{
		let ab_buf                 = RingBuffer::<u8>::new( a_buf );
		let ba_buf                 = RingBuffer::<u8>::new( b_buf );
		let (ab_reader, ab_writer) = ab_buf.split();
		let (ba_reader, ba_writer) = ba_buf.split();

		( Endpoint { writer: ab_writer, reader: ba_reader }, Endpoint { writer: ba_writer, reader: ab_reader } )
	}
}



impl AsyncRead for Endpoint
{
	fn poll_read( mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut [u8] ) -> Poll< io::Result<usize> >
	{
		let poll = Pin::new( &mut self.reader ).poll_read( cx, buf );

		log::trace!( "poll_read() => {:?}", poll );
		poll
	}
}



impl AsyncWrite for Endpoint
{
	fn poll_write( mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8] ) -> Poll< io::Result<usize> >
	{
		let poll = Pin::new( &mut self.writer ).poll_write( cx, buf );

		log::trace!( "poll_write() => {:?}", poll );
		poll
	}


	fn poll_flush( mut self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< io::Result<()> >
	{
		let poll = AsyncWrite::poll_flush( Pin::new(&mut self.writer), cx );

		log::trace!( "poll_flush() => {:?}", poll );
		poll
	}


	fn poll_close( mut self: Pin<&mut Self>, cx: &mut Context<'_> ) -> Poll< io::Result<()> >
	{
		let poll = AsyncWrite::poll_close( Pin::new(&mut self.writer), cx );

		log::trace!( "poll_close() => {:?}", poll );
		poll
	}
}
