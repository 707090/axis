function padB64(value: string): string {
  const pad = (4 - (value.length % 4)) % 4
  return value + '='.repeat(pad)
}

export function b64urlToBuffer(value: string): ArrayBuffer {
  const binary = atob(padB64(value.replace(/-/g, '+').replace(/_/g, '/')))
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i)
  return bytes.buffer
}

export function bufferToB64url(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer)
  let binary = ''
  for (const byte of bytes) binary += String.fromCharCode(byte)
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

function decodeDescriptorList(list: unknown): PublicKeyCredentialDescriptor[] | undefined {
  if (!Array.isArray(list)) return undefined
  return list.map((item) => {
    const descriptor = item as { type: PublicKeyCredentialType; id: string; transports?: AuthenticatorTransport[] }
    return {
      type: descriptor.type,
      id: b64urlToBuffer(descriptor.id),
      transports: descriptor.transports,
    }
  })
}

export function creationOptionsFromJson(json: Record<string, unknown>): CredentialCreationOptions {
  const publicKey = (json.publicKey ?? json) as Record<string, unknown>
  const user = publicKey.user as { id: string; name: string; displayName: string }
  return {
    publicKey: {
      ...(publicKey as unknown as PublicKeyCredentialCreationOptions),
      challenge: b64urlToBuffer(String(publicKey.challenge)),
      user: {
        name: user.name,
        displayName: user.displayName,
        id: b64urlToBuffer(user.id),
      },
      excludeCredentials: decodeDescriptorList(publicKey.excludeCredentials),
    },
  }
}

export function requestOptionsFromJson(json: Record<string, unknown>): CredentialRequestOptions {
  const publicKey = (json.publicKey ?? json) as Record<string, unknown>
  return {
    publicKey: {
      ...(publicKey as unknown as PublicKeyCredentialRequestOptions),
      challenge: b64urlToBuffer(String(publicKey.challenge)),
      allowCredentials: decodeDescriptorList(publicKey.allowCredentials) ?? [],
    },
  }
}

function encodeCredential(credential: Credential): Record<string, unknown> {
  const pk = credential as PublicKeyCredential
  const response = pk.response
  const clientExtensionResults =
    typeof pk.getClientExtensionResults === 'function' ? pk.getClientExtensionResults() : {}
  const encoded: Record<string, unknown> = {
    id: pk.id,
    rawId: bufferToB64url(pk.rawId),
    type: pk.type,
    clientExtensionResults,
    response: {
      clientDataJSON: bufferToB64url(response.clientDataJSON),
    },
  }
  const attestation = response as AuthenticatorAttestationResponse
  if ('attestationObject' in attestation) {
    const body = encoded.response as Record<string, unknown>
    body.attestationObject = bufferToB64url(attestation.attestationObject)
    if (typeof attestation.getTransports === 'function') {
      body.transports = attestation.getTransports()
    }
  }
  const assertion = response as AuthenticatorAssertionResponse
  if ('authenticatorData' in assertion) {
    const body = encoded.response as Record<string, unknown>
    body.authenticatorData = bufferToB64url(assertion.authenticatorData)
    body.signature = bufferToB64url(assertion.signature)
    body.userHandle = assertion.userHandle ? bufferToB64url(assertion.userHandle) : null
  }
  return encoded
}

export async function createPasskey(optionsJson: Record<string, unknown>): Promise<Record<string, unknown>> {
  if (!window.PublicKeyCredential) {
    throw new Error('This browser does not support passkeys.')
  }
  const credential = await navigator.credentials.create(creationOptionsFromJson(optionsJson))
  if (!credential) throw new Error('Passkey creation was cancelled.')
  return encodeCredential(credential)
}

export async function getPasskey(optionsJson: Record<string, unknown>): Promise<Record<string, unknown>> {
  if (!window.PublicKeyCredential) {
    throw new Error('This browser does not support passkeys.')
  }
  const credential = await navigator.credentials.get(requestOptionsFromJson(optionsJson))
  if (!credential) throw new Error('Passkey sign-in was cancelled.')
  return encodeCredential(credential)
}
