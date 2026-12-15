// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use polyact_api::ImageEditRequest;
use polyact_api::ImageGenerationRequest;
use polyact_api::ImageRequestError;
use polyact_api::ImageResponse;
use polyact_api::ImagesClient;
use polyact_api::ReqwestTransport;
use polyact_api::X_POLYACT_TURN_METADATA_HEADER;
use polyact_api::map_api_error;
use polyact_http_client::ClientRouteClass;
use polyact_http_client::HttpClientFactory;
use polyact_login::default_client::add_originator_header;
use polyact_login::default_client::create_transport_for_routes_async;
use polyact_model_provider::SharedModelProvider;
use polyact_protocol::error::PolyActErr;
use http::HeaderMap;
use http::HeaderValue;

const X_POLYACT_IMAGE_TURN_ID_HEADER: &str = "x-codex-image-turn-id";

pub(crate) struct ImageBackendError {
    message: String,
    polyact_error: Box<PolyActErr>,
    imagegen_request_id: Option<String>,
}

impl ImageBackendError {
    fn from_image_request(error: ImageRequestError) -> Self {
        let (error, imagegen_request_id) = error.into_parts();
        let message = error.to_string();
        Self {
            message,
            polyact_error: Box::new(map_api_error(error)),
            imagegen_request_id,
        }
    }

    fn from_message(message: String) -> Self {
        Self {
            polyact_error: Box::new(PolyActErr::Stream(message.clone())),
            message,
            imagegen_request_id: None,
        }
    }

    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    pub(crate) fn polyact_error(&self) -> &PolyActErr {
        &self.polyact_error
    }

    pub(crate) fn imagegen_request_id(&self) -> Option<&str> {
        self.imagegen_request_id.as_deref()
    }
}

#[derive(Clone)]
pub(crate) struct PolyActImagesBackend {
    provider: SharedModelProvider,
    http_client_factory: HttpClientFactory,
    originator: Option<String>,
}

impl PolyActImagesBackend {
    /// Creates a backend that sends image requests through the active model provider.
    pub(crate) fn new(
        provider: SharedModelProvider,
        http_client_factory: HttpClientFactory,
        originator: Option<String>,
    ) -> Self {
        Self {
            provider,
            http_client_factory,
            originator,
        }
    }

    /// Resolves the provider and auth required for the current image API request.
    async fn client(&self) -> Result<ImagesClient<ReqwestTransport>, ImageBackendError> {
        let setup = polyact_model_provider::resolve_request(
            self.provider.as_ref(),
            /*scope*/ None,
            /*routing*/ None,
            self.http_client_factory.clone(),
        )
        .await
        .map_err(|err| ImageBackendError::from_message(err.to_string()))?;
        let transport = create_transport_for_routes_async(
            setup.http_client_factory,
            ClientRouteClass::Api,
            setup.redirect_policy,
        )
        .await
        .map_err(|err| ImageBackendError::from_message(err.to_string()))?;
        Ok(ImagesClient::new(
            transport,
            setup.api_provider,
            setup.api_auth,
        ))
    }

    /// Sends a standalone image generation request through the configured Images client.
    pub(crate) async fn generate(
        &self,
        request: ImageGenerationRequest,
        turn_id: &str,
        polyact_turn_metadata: Option<&str>,
    ) -> Result<(ImageResponse, Option<String>), ImageBackendError> {
        self.client()
            .await?
            .generate(
                &request,
                image_request_headers(self.originator.as_deref(), turn_id, polyact_turn_metadata),
            )
            .await
            .map_err(ImageBackendError::from_image_request)
    }

    /// Sends a standalone image edit request through the configured Images client.
    pub(crate) async fn edit(
        &self,
        request: ImageEditRequest,
        turn_id: &str,
        polyact_turn_metadata: Option<&str>,
    ) -> Result<(ImageResponse, Option<String>), ImageBackendError> {
        self.client()
            .await?
            .edit(
                &request,
                image_request_headers(self.originator.as_deref(), turn_id, polyact_turn_metadata),
            )
            .await
            .map_err(ImageBackendError::from_image_request)
    }
}

fn image_request_headers(
    originator: Option<&str>,
    turn_id: &str,
    polyact_turn_metadata: Option<&str>,
) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Ok(turn_id) = HeaderValue::from_str(turn_id) {
        headers.insert(X_POLYACT_IMAGE_TURN_ID_HEADER, turn_id);
    }
    if let Some(originator) = originator {
        add_originator_header(&mut headers, originator);
    }

    if let Some(metadata) = polyact_turn_metadata
        && let Ok(metadata) = HeaderValue::from_str(metadata)
    {
        headers.insert(X_POLYACT_TURN_METADATA_HEADER, metadata);
    }

    headers
}
