use crate::import::*;


/// A RingBuffer that implements `AsyncRead` and `AsyncWrite` from the futures library for `u8`, and
/// `Stream` and `Sink` for any `T`.
///
/// Used as one object, its reads and writes are connected to a single ring buffer. It's good for
/// low level unit tests (eg. framing a connection with a codec) and verifying that a codec writes
/// the correct data.
///
/// With [`split`](RingBuffer::split) you get a [`WriteHalf`] and a [`ReadHalf`], which you can use
/// from different tasks or threads. They don't lock: the buffer is a lock-free single producer,
/// single consumer ring buffer. Dropping the `WriteHalf` closes the buffer, so the `ReadHalf` will
/// return the remaining data and then end.
///
/// If you want to mock a network connection, use [Endpoint](crate::Endpoint).
//
pub struct RingBuffer<T> { reader: ReadHalf<T>, writer: WriteHalf<T> }
/// The reading end of a [`RingBuffer`]. Implements `Stream`, and `AsyncRead` for `u8`.
///
/// When it's dropped, writes that still fit in the buffer succeed, like on the send buffer of a
/// socket, but once the buffer is full the writer gets [`std::io::ErrorKind::BrokenPipe`] instead
/// of waiting forever for a reader that is gone.
//
pub struct ReadHalf<T> { pub(crate) consumer: rtrb::Consumer<T>, pub(crate) shared: Arc<Shared> }
/// The writing end of a [`RingBuffer`]. Implements `Sink`, and `AsyncWrite` for `u8`. Dropping it closes the
/// buffer, just like `AsyncWriteExt::close`.
//
pub struct WriteHalf<T> { pub(crate) producer: rtrb::Producer<T>, pub(crate) shared: Arc<Shared> }


// What the two halves share besides the buffer itself.
//
#[ derive( Default ) ]
//
pub(crate) struct Shared
{
	pub(crate) read_waker : AtomicWaker ,
	pub(crate) write_waker: AtomicWaker ,
	pub(crate) closed     : AtomicBool  ,
	pub(crate) reader_gone: AtomicBool  ,
}



impl<T> RingBuffer<T>
{
	/// Create a new `RingBuffer<T>` with a defined capacity. Note that `capacity != length`, similar
	/// to Vec.
	///
	/// # Panics
	///
	/// When `capacity` is zero: nothing could ever be written or read, so every read and write
	/// would hang.
	//
	pub fn new( capacity: usize ) -> Self
	{
		assert!( capacity > 0, "futures_ringbuf: the capacity of a RingBuffer can't be zero" );

		let (writer, reader) = Self::halves( capacity );

		Self { reader, writer }
	}


	/// Split the buffer in its reading and writing end, which can be used from different tasks or
	/// threads without locking.
	//
	pub fn split( self ) -> (ReadHalf<T>, WriteHalf<T>)
	{
		(self.reader, self.writer)
	}


	/// The total capacity of the buffer
	//
	pub fn capacity( &self ) -> usize
	{
		self.writer.capacity()
	}


	/// Whether there is no data at all in the buffer.
	//
	pub fn is_empty( &self ) -> bool
	{
		self.reader.is_empty()
	}


	/// Whether the buffer is completely full.
	//
	pub fn is_full( &self ) -> bool
	{
		self.writer.is_full()
	}


	/// The length of the data in the buffer.
	//
	pub fn len( &self ) -> usize
	{
		self.reader.len()
	}


	/// How much free space there is left in the container. On empty, `remaining == capacity`
	//
	pub fn remaining( &self ) -> usize
	{
		self.writer.remaining()
	}


	pub(crate) fn reader_mut( &mut self ) -> &mut ReadHalf<T>
	{
		&mut self.reader
	}


	pub(crate) fn writer_mut( &mut self ) -> &mut WriteHalf<T>
	{
		&mut self.writer
	}


	fn halves( capacity: usize ) -> (WriteHalf<T>, ReadHalf<T>)
	{
		let (producer, consumer) = rtrb::RingBuffer::new( capacity );
		let shared               = Arc::new( Shared::default() );

		( WriteHalf { producer, shared: shared.clone() }, ReadHalf { consumer, shared } )
	}
}



impl<T> ReadHalf<T>
{
	/// The total capacity of the buffer
	//
	pub fn capacity( &self ) -> usize
	{
		self.consumer.buffer().capacity()
	}


	/// Whether there is no data at all in the buffer.
	//
	pub fn is_empty( &self ) -> bool
	{
		self.consumer.is_empty()
	}


	/// The length of the data in the buffer.
	//
	pub fn len( &self ) -> usize
	{
		self.consumer.slots()
	}
}



impl<T> WriteHalf<T>
{
	/// The total capacity of the buffer
	//
	pub fn capacity( &self ) -> usize
	{
		self.producer.buffer().capacity()
	}


	/// Whether the buffer is completely full.
	//
	pub fn is_full( &self ) -> bool
	{
		self.producer.is_full()
	}


	/// How much free space there is left in the container. On empty, `remaining == capacity`
	//
	pub fn remaining( &self ) -> usize
	{
		self.producer.slots()
	}


	// Close the buffer and wake up the reader, so it can return the remaining data and then end.
	//
	pub(crate) fn close_buffer( &self )
	{
		self.shared.closed.store( true, Release );
		self.shared.read_waker.wake();
	}
}



impl<T> Drop for WriteHalf<T>
{
	fn drop( &mut self )
	{
		self.close_buffer();
	}
}


// Our own flag rather than rtrb's `is_abandoned`: rtrb only sets that when the consumer is dropped,
// after this runs, so a writer woken here could still see the reader as alive and wait forever.
//
impl<T> Drop for ReadHalf<T>
{
	fn drop( &mut self )
	{
		self.shared.reader_gone.store( true, Release );
		self.shared.write_waker.wake();
	}
}


impl<T> fmt::Debug for RingBuffer<T>
{
	fn fmt( &self, f: &mut fmt::Formatter<'_> ) -> fmt::Result
	{
		write!( f, "RingBuffer with capacity: {}", self.capacity() )
	}
}


impl<T> fmt::Debug for ReadHalf<T>
{
	fn fmt( &self, f: &mut fmt::Formatter<'_> ) -> fmt::Result
	{
		write!( f, "ReadHalf of RingBuffer with capacity: {}", self.capacity() )
	}
}


impl<T> fmt::Debug for WriteHalf<T>
{
	fn fmt( &self, f: &mut fmt::Formatter<'_> ) -> fmt::Result
	{
		write!( f, "WriteHalf of RingBuffer with capacity: {}", self.capacity() )
	}
}


#[ cfg( test ) ]
//
mod tests
{
	use super::*;


	#[ test ]
	#[ should_panic( expected = "can't be zero" ) ]
	//
	fn zero_capacity()
	{
		let _ = RingBuffer::<u8>::new(0);
	}
}
