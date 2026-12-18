#![ cfg_attr( nightly, feature(doc_cfg)                         ) ]
#![ doc = include_str!( "../README.md" )                          ]
#![ doc     ( html_root_url = "https://docs.rs/futures_ringbuf" ) ]
#![ deny    ( missing_docs                                      ) ]
#![ forbid  ( unsafe_code                                       ) ]
#![ allow   ( clippy::suspicious_else_formatting                ) ]

#![ warn
(
	missing_debug_implementations ,
	nonstandard_style             ,
	rust_2018_idioms              ,
	trivial_casts                 ,
	trivial_numeric_casts         ,
	unused_extern_crates          ,
	unused_qualifications         ,
	single_use_lifetimes          ,
	unreachable_pub               ,
	variant_size_differences      ,
)]

mod ring_buffer;

pub use self::ring_buffer::*;

mod async_read  ;
mod async_write ;
mod endpoint    ;

#[ cfg(not( target_arch = "wasm32" )) ] mod blocking;
#[ cfg(not( target_arch = "wasm32" )) ] pub use blocking::*;

mod sink   ;
mod stream ;

pub use endpoint::*;


#[ cfg( feature = "sketchy" ) ] mod dictator;
#[ cfg( feature = "sketchy" ) ] mod sketchy;
#[ cfg( feature = "sketchy" ) ] pub use dictator::*;
#[ cfg( feature = "sketchy" ) ] pub use sketchy::*;


// External dependencies
//
mod import
{
	pub(crate) use
	{
		futures :: { task::AtomicWaker, AsyncRead, AsyncWrite, Sink, Stream                                } ,
		std     :: { fmt, io, pin::Pin, sync::Arc                                                          } ,
		std     :: { sync::atomic::{ AtomicBool, Ordering::{ Acquire, Release } }, task::{ Context, Poll } } ,
	};


	#[ cfg(any( test, not(target_arch = "wasm32") )) ] pub(crate) use futures::{ executor::block_on, AsyncReadExt, AsyncWriteExt };
	#[ cfg(not( target_arch = "wasm32" )           ) ] pub(crate) use futures::{ SinkExt           , StreamExt                   };



	#[ cfg( test ) ]
	//
	pub(crate) use
	{
		futures_test::task :: new_count_waker ,
		pretty_assertions  :: assert_eq       ,
	};
}
