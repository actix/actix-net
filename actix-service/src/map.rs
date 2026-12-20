use alloc::{boxed::Box, sync::Arc};
use core::{
    future::Future,
    marker::PhantomData,
    pin::Pin,
    task::{ready, Context, Poll},
};

use async_lock::{futures::LockArc, Mutex};
use pin_project_lite::pin_project;

use super::{Service, ServiceFactory};

/// Service for the `map` combinator, changing the type of a service's response.
///
/// This is created by the `ServiceExt::map` method.
pub struct Map<A, F, Req, Res> {
    service: A,
    f: Arc<Mutex<F>>,
    _t: PhantomData<fn(Req) -> Res>,
}

impl<A, F, Req, Res> Map<A, F, Req, Res> {
    /// Create new `Map` combinator
    pub(crate) fn new(service: A, f: F) -> Self
    where
        A: Service<Req>,
        F: FnMut(A::Response) -> Res,
    {
        Self {
            service,
            f: Arc::new(Mutex::new(f)),
            _t: PhantomData,
        }
    }
}

impl<A, F, Req, Res> Clone for Map<A, F, Req, Res>
where
    A: Clone,
{
    fn clone(&self) -> Self {
        Map {
            service: self.service.clone(),
            f: Arc::clone(&self.f),
            _t: PhantomData,
        }
    }
}

impl<A, F, Req, Res> Service<Req> for Map<A, F, Req, Res>
where
    A: Service<Req>,
    F: FnMut(A::Response) -> Res,
{
    type Response = Res;
    type Error = A::Error;
    type Future = MapFuture<A, F, Req, Res>;

    crate::forward_ready!(service);

    fn call(&self, req: Req) -> Self::Future {
        MapFuture {
            f: Arc::clone(&self.f),
            fut: self.service.call(req),
            waiting: None,
        }
    }
}

pin_project! {
    pub struct MapFuture<A, F, Req, Res>
    where
        A: Service<Req>,
        F: FnMut(A::Response) -> Res,
    {
        f: Arc<Mutex<F>>,
        #[pin]
        fut: A::Future,
        waiting: Option<(Pin<Box<LockArc<F>>>, A::Response)>,
    }
}

impl<A, F, Req, Res> Future for MapFuture<A, F, Req, Res>
where
    A: Service<Req>,
    F: FnMut(A::Response) -> Res,
{
    type Output = Result<Res, A::Error>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        let (mut lock, resp) = match this.waiting.take() {
            Some(waiting) => waiting,
            None => {
                let resp = ready!(this.fut.poll(cx))?;

                if let Some(mut f) = this.f.try_lock() {
                    return Poll::Ready(Ok(f(resp)));
                }

                // Only allocate a waiter if another response is being mapped.
                (Box::pin(this.f.lock_arc()), resp)
            }
        };

        match lock.as_mut().poll(cx) {
            Poll::Ready(mut f) => Poll::Ready(Ok(f(resp))),
            Poll::Pending => {
                *this.waiting = Some((lock, resp));
                Poll::Pending
            }
        }
    }
}

/// `MapNewService` new service combinator
pub struct MapServiceFactory<A, F, Req, Res> {
    a: A,
    f: F,
    r: PhantomData<fn(Req) -> Res>,
}

impl<A, F, Req, Res> MapServiceFactory<A, F, Req, Res> {
    /// Create new `Map` new service instance
    pub(crate) fn new(a: A, f: F) -> Self
    where
        A: ServiceFactory<Req>,
        F: FnMut(A::Response) -> Res,
    {
        Self {
            a,
            f,
            r: PhantomData,
        }
    }
}

impl<A, F, Req, Res> Clone for MapServiceFactory<A, F, Req, Res>
where
    A: Clone,
    F: Clone,
{
    fn clone(&self) -> Self {
        Self {
            a: self.a.clone(),
            f: self.f.clone(),
            r: PhantomData,
        }
    }
}

impl<A, F, Req, Res> ServiceFactory<Req> for MapServiceFactory<A, F, Req, Res>
where
    A: ServiceFactory<Req>,
    F: FnMut(A::Response) -> Res + Clone,
{
    type Response = Res;
    type Error = A::Error;

    type Config = A::Config;
    type Service = Map<A::Service, F, Req, Res>;
    type InitError = A::InitError;
    type Future = MapServiceFuture<A, F, Req, Res>;

    fn new_service(&self, cfg: A::Config) -> Self::Future {
        MapServiceFuture::new(self.a.new_service(cfg), self.f.clone())
    }
}

pin_project! {
    pub struct MapServiceFuture<A, F, Req, Res>
    where
        A: ServiceFactory<Req>,
        F: FnMut(A::Response) -> Res,
    {
        #[pin]
        fut: A::Future,
        f: Option<F>,
    }
}

impl<A, F, Req, Res> MapServiceFuture<A, F, Req, Res>
where
    A: ServiceFactory<Req>,
    F: FnMut(A::Response) -> Res,
{
    fn new(fut: A::Future, f: F) -> Self {
        MapServiceFuture { f: Some(f), fut }
    }
}

impl<A, F, Req, Res> Future for MapServiceFuture<A, F, Req, Res>
where
    A: ServiceFactory<Req>,
    F: FnMut(A::Response) -> Res,
{
    type Output = Result<Map<A::Service, F, Req, Res>, A::InitError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        if let Poll::Ready(svc) = this.fut.poll(cx)? {
            Poll::Ready(Ok(Map::new(svc, this.f.take().unwrap())))
        } else {
            Poll::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use core::future::{ready, Ready};

    use futures_util::future::lazy;

    use super::*;
    use crate::{fn_service, IntoServiceFactory, ServiceExt, ServiceFactoryExt};

    struct Srv;

    impl Service<()> for Srv {
        type Response = ();
        type Error = ();
        type Future = Ready<Result<(), ()>>;

        crate::always_ready!();

        fn call(&self, _: ()) -> Self::Future {
            ready(Ok(()))
        }
    }

    #[tokio::test]
    async fn test_poll_ready() {
        let srv = Srv.map(|_| "ok");
        let res = lazy(|cx| srv.poll_ready(cx)).await;
        assert_eq!(res, Poll::Ready(Ok(())));
    }

    #[tokio::test]
    async fn test_call() {
        let srv = Srv.map(|_| "ok");
        let res = srv.call(()).await;
        assert!(res.is_ok());
        assert_eq!(res.unwrap(), "ok");
    }

    #[tokio::test]
    async fn map_preserves_closure_state() {
        let echo = fn_service(|x: u32| ready(Ok::<_, ()>(x)));
        let mut count = 0;
        let srv = ServiceExt::map(echo, move |x| {
            count += 1;
            (count, x)
        });

        assert_eq!(srv.call(10).await, Ok((1, 10)));
        assert_eq!(srv.call(20).await, Ok((2, 20)));
        assert_eq!(srv.call(30).await, Ok((3, 30)));
        assert_eq!(srv.clone().call(40).await, Ok((4, 40)));
    }

    #[tokio::test]
    async fn map_waits_without_polling_a_completed_response_again() {
        let srv = Srv.map(|_| "ok");
        let guard = srv.f.lock().await;
        let mut call = srv.call(());

        assert!(lazy(|cx| Pin::new(&mut call).poll(cx)).await.is_pending());

        drop(guard);
        assert_eq!(call.await, Ok("ok"));
    }

    #[tokio::test]
    async fn map_clones_closure_per_service() {
        let mut count = 0;
        let factory = (|| ready(Ok::<_, ()>(Srv))).into_factory().map(move |_| {
            count += 1;
            count
        });

        let first = factory.new_service(&()).await.unwrap();
        let second = factory.new_service(&()).await.unwrap();

        assert_eq!(first.call(()).await, Ok(1));
        assert_eq!(first.call(()).await, Ok(2));
        assert_eq!(second.call(()).await, Ok(1));
    }
}
