#include <curl/curl.h>
#include <openssl/evp.h>
#include <openssl/pem.h>
#include <openssl/rsa.h>
#include <string.h>
struct response {unsigned char *buf;size_t used,cap;};
static size_t append(char *buf,size_t sz,size_t count,void *ctx){
 struct response *out=ctx;
 if(sz && count>(out->cap-out->used)/sz)return 0;
 size_t n=sz*count;memcpy(out->buf+out->used,buf,n);out->used+=n;return n;
}
/* Access serialized by the Rust client. URLs and trust policy are server-owned. */
int orbita_https(int token,const char *form,unsigned char *out,size_t cap,size_t *written){
 static CURL *client;
 if(!client){if(curl_global_init(CURL_GLOBAL_DEFAULT)!=CURLE_OK)return 0;client=curl_easy_init();}
 if(!client)return 0;
 struct response body={out,0,cap};curl_easy_reset(client);
 curl_easy_setopt(client,CURLOPT_URL,token?"https://oauth2.googleapis.com/token":"https://www.googleapis.com/oauth2/v1/certs");
 curl_easy_setopt(client,CURLOPT_NOSIGNAL,1L);
 curl_easy_setopt(client,CURLOPT_CONNECTTIMEOUT_MS,3000L);
 curl_easy_setopt(client,CURLOPT_TIMEOUT_MS,7000L);
 curl_easy_setopt(client,CURLOPT_WRITEFUNCTION,append);
 curl_easy_setopt(client,CURLOPT_WRITEDATA,&body);
 if(token)curl_easy_setopt(client,CURLOPT_POSTFIELDS,form);
 CURLcode rc=curl_easy_perform(client);long status=0;
 curl_easy_getinfo(client,CURLINFO_RESPONSE_CODE,&status);curl_easy_reset(client);
 *written=body.used;return rc==CURLE_OK && status==200;
}
int orbita_verify(const unsigned char *pem,int len,const unsigned char *data,size_t size,const unsigned char *sig,size_t slen){
 BIO *bio=BIO_new_mem_buf(pem,len);X509 *cert=bio?PEM_read_bio_X509(bio,NULL,NULL,NULL):NULL;
 EVP_PKEY *key=cert?X509_get_pubkey(cert):NULL;EVP_MD_CTX *ctx=EVP_MD_CTX_new();EVP_PKEY_CTX *pk=NULL;
 int ok=key && ctx && EVP_PKEY_base_id(key)==EVP_PKEY_RSA && EVP_PKEY_bits(key)>=2048 &&
 X509_cmp_current_time(X509_get0_notBefore(cert))<0 && X509_cmp_current_time(X509_get0_notAfter(cert))>0 &&
 EVP_DigestVerifyInit(ctx,&pk,EVP_sha256(),NULL,key)==1 && EVP_PKEY_CTX_set_rsa_padding(pk,RSA_PKCS1_PADDING)>0 &&
 EVP_DigestVerify(ctx,sig,slen,data,size)==1;
 EVP_MD_CTX_free(ctx);EVP_PKEY_free(key);X509_free(cert);BIO_free(bio);return ok;
}
