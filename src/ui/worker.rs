//! Generic Relm4 [`Worker`] that forwards a [`Stream`] of values as component
//! outputs.
//!
//! This lets long-running service streams be owned by Relm4 instead of living
//! as orphaned `tokio` tasks spawned manually in `App::init`.

use std::fmt::Debug;
use std::marker::PhantomData;
use std::pin::Pin;

use futures::{Stream, StreamExt as _};
use relm4::{ComponentSender, Worker};

/// A headless worker that consumes a stream and emits each item.
pub struct ServiceWorker<T: Send + Debug + 'static>(PhantomData<T>);

impl<T: Send + Debug + 'static> Worker for ServiceWorker<T> {
    type Init = Pin<Box<dyn Stream<Item = T> + Send>>;
    type Input = ();
    type Output = T;

    fn init(init: Self::Init, sender: ComponentSender<Self>) -> Self {
        let output = sender.clone();
        sender.command(|_, _| async move {
            let mut stream = init;
            while let Some(item) = stream.next().await {
                let _ = output.output(item);
            }
        });
        Self(PhantomData)
    }

    fn update(&mut self, _: Self::Input, _sender: ComponentSender<Self>) {}
}
