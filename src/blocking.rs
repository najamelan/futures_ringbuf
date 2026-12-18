use crate::{ import::*, ReadHalf, WriteHalf };


/// The writing end of a [`RingBuffer`](crate::RingBuffer) for code that isn't async: it blocks the
/// thread instead of returning `Pending`. Get it with [`WriteHalf::into_blocking`].
///
/// It implements `std::io::Write` for `u8`, and has [`send`](BlockingWriter::send) for any `T`.
/// The other end can be async, or blocking on another thread. It behaves like the [`WriteHalf`]:
/// writing waits while the buffer is full, dropping it or calling [`close`](BlockingWriter::close)
/// ends the stream for the reader, and when the reader is gone, writes that fit still succeed, then
/// return `io::ErrorKind::BrokenPipe`.
///
/// Don't use it in async code: blocking there keeps the executor from running other tasks, and with
/// the reader on the same thread, it waits forever. Inside an executor of the futures library it
/// panics. Use the [`WriteHalf`] in async code.
///
/// Not available on wasm, where the main thread can't block.
//
pub struct BlockingWriter<T> { inner: WriteHalf<T> }
/// The reading end of a [`RingBuffer`](crate::RingBuffer) for code that isn't async: it blocks the
/// thread instead of returning `Pending`. Get it with [`ReadHalf::into_blocking`].
///
/// It implements `std::io::Read` for `u8`, and has [`recv`](BlockingReader::recv) for any `T`. The
/// other end can be async, or blocking on another thread. It behaves like the [`ReadHalf`]: reading
/// waits while the buffer is empty, and when the writer is closed or dropped, it returns the
/// remaining data and then the end of the stream.
///
/// Don't use it in async code: blocking there keeps the executor from running other tasks, and with
/// the writer on the same thread, it waits forever. Inside an executor of the futures library it
/// panics. Use the [`ReadHalf`] in async code.
///
/// Not available on wasm, where the main thread can't block.
//
pub struct BlockingReader<T> { inner: ReadHalf<T> }


impl<T> WriteHalf<T>
{
	/// Turn this into a writer that blocks the thread instead of returning `Pending`, for code that
	/// isn't async.
	//
	pub fn into_blocking( self ) -> BlockingWriter<T>
	{
		BlockingWriter { inner: self }
	}
}


impl<T> ReadHalf<T>
{
	/// Turn this into a reader that blocks the thread instead of returning `Pending`, for code that
	/// isn't async.
	//
	pub fn into_blocking( self ) -> BlockingReader<T>
	{
		BlockingReader { inner: self }
	}
}



impl<T> BlockingWriter<T>
{
	/// Send an item, waiting while the buffer is full.
	///
	/// Returns a `io::ErrorKind::NotConnected` error after [`close`](BlockingWriter::close), and a
	/// `io::ErrorKind::BrokenPipe` error when the buffer is full and the reader is gone.
	//
	pub fn send( &mut self, item: T ) -> io::Result<()>
	{
		block_on( SinkExt::send(&mut self.inner, item) )
	}


	/// Close the buffer. The reader gets what's left in it, and then the end of the stream. Dropping
	/// the writer does the same.
	//
	pub fn close( &mut self )
	{
		self.inner.close_buffer();
	}


	/// The async writer back.
	//
	pub fn into_inner( self ) -> WriteHalf<T>
	{
		self.inner
	}
}



impl<T> BlockingReader<T>
{
	/// Take the next item, waiting while the buffer is empty. Returns `None` when the writer is closed
	/// or dropped and all items have been taken.
	//
	pub fn recv( &mut self ) -> Option<T>
	{
		block_on( StreamExt::next(&mut self.inner) )
	}


	/// The async reader back.
	//
	pub fn into_inner( self ) -> ReadHalf<T>
	{
		self.inner
	}
}



impl io::Write for BlockingWriter<u8>
{
	/// Waits while the buffer is full, then writes as much as fits.
	//
	fn write( &mut self, buf: &[u8] ) -> io::Result<usize>
	{
		block_on( AsyncWriteExt::write(&mut self.inner, buf) )
	}


	/// The data is in the buffer as soon as it's written, this is a noop.
	//
	fn flush( &mut self ) -> io::Result<()>
	{
		Ok(())
	}
}



impl io::Read for BlockingReader<u8>
{
	/// Waits while the buffer is empty, then reads as much as there is. Returns `Ok(0)` when the
	/// writer is closed or dropped and the buffer is empty.
	//
	fn read( &mut self, buf: &mut [u8] ) -> io::Result<usize>
	{
		block_on( AsyncReadExt::read(&mut self.inner, buf) )
	}
}


impl<T> fmt::Debug for BlockingWriter<T>
{
	fn fmt( &self, f: &mut fmt::Formatter<'_> ) -> fmt::Result
	{
		write!( f, "BlockingWriter of RingBuffer with capacity: {}", self.inner.capacity() )
	}
}


impl<T> fmt::Debug for BlockingReader<T>
{
	fn fmt( &self, f: &mut fmt::Formatter<'_> ) -> fmt::Result
	{
		write!( f, "BlockingReader of RingBuffer with capacity: {}", self.inner.capacity() )
	}
}
